#![cfg(not(target_arch = "wasm32"))]

use std::collections::HashMap;
use std::sync::Arc;
use std::task::Poll;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use ffxi_dat::chunk::ChunkNode;
use ffxi_dat::particle_gen::{AttachType, ParticleGeneratorDef};
use ffxi_dat::weather::WeatherTypeId;
use ffxi_dat::ChunkKind;
use kuluu_snapshot::Vec3 as WireVec3;

use crate::particle_sim::{
    spawn_bound_zone_particle_generator, ParticleSimulator, ZoneGeneratorOptions,
};
use crate::scheduler_runtime::{parse_action_tree, ActionAssets};
use crate::zone_clouds::CLOUD_CANOPY_GENERATOR_NAMES;
use ffxi_dat::weather::find_weat_type;
use kuluu_render_actors::scene::mzb_to_bevy;
use kuluu_render_core::snapshot::{effective_zone_file_id, SceneState};
use kuluu_render_gfx::mesh_link::{link_zone_mesh_at, ResourceScopes, ZoneMeshLookup};
use kuluu_render_gfx::weather_transition::{WeatherTransition, WeatherTransitionSet};
use kuluu_render_gfx::zone_dat::{
    require_zone_dats, MainThreadWork, ZoneDat, ZoneDatSet, ZoneDats,
};

// The directory holding a zone's per-weather environment subtrees.
pub const WEAT_DIR: WeatherTypeId = *b"weat";

// Subtrees under weat/<tag>/ that another module already draws: the lens-flare chain is projected
// in screen space by lens_flare.rs, the star dome and the cloud canopies by zone_clouds.rs, and
// the sun/moon billboards by celestial_particles.rs.
const LENS_FLARE_SUBDIR_PREFIX: &[u8] = b"lf";
const OTHER_MODULE_SUBDIRS: [WeatherTypeId; 3] = [*b"lens", *b"star", *b"moon"];

/// Subdirectories whose generators no sky-sheet path draws: the star dome, the moon set and `lens`.
///
/// An `lf*` directory is absent here on purpose. Its Sun-attached members (`sun1`, `sun5`) belong
/// to the lens flare, but its unattached camera-follow sun glows (`sun2` to `sun4`) are ordinary
/// sky sheets that `zone_clouds.rs` draws.
pub(crate) fn not_a_sky_sheet_dir(subdir: WeatherTypeId) -> bool {
    OTHER_MODULE_SUBDIRS.contains(&subdir)
}

pub(crate) fn owned_elsewhere(subdir: WeatherTypeId) -> bool {
    subdir.starts_with(LENS_FLARE_SUBDIR_PREFIX) || OTHER_MODULE_SUBDIRS.contains(&subdir)
}

// research/XIClient/src/XIClient/source/World/Weather/WeatherTransition.cpp ActivateWeatherGenerators — activation
// walks the weat/<tag> container for Generator resources and takes every one whose
// `flags & 0x1000` is set, which is the bit we parse as `auto_run`. The rest is ours, not retail's:
// it keeps this module off surfaces another one already draws. A life of 0 marks a persistent
// billboard (the cloud canopies, the sky sheets) rather than a timed emitter — the same split
// zone_particles.rs draws for the zone's own scenery.
fn is_precipitation(name: [u8; 4], def: &ParticleGeneratorDef) -> bool {
    def.auto_run
        && def.max_life_frames > 0.0
        && !matches!(def.attach_type, AttachType::Sun | AttachType::Moon)
        && !CLOUD_CANOPY_GENERATOR_NAMES.contains(&name)
}

/// One generator chunk of a `weat/<tag>` container.
#[derive(Clone, Copy)]
struct WeatherGenerator {
    name: [u8; 4],
    /// The directory that holds the chunk. Its point lists and tracks resolve there first.
    directory: [u8; 4],
    def: ParticleGeneratorDef,
    /// The chunk's byte offset in the zone DAT, where its resource links start their search
    /// (`kuluu_render_gfx::mesh_link`).
    offset: usize,
}

// research/XIClient/src/XIClient/source/Resource/FileResource.cpp FileResource::SearchCurrentContainerWithCallback — the container walk is
// sequential over everything nested below the starting container, so weat/rain/kino and
// weat/rain/hamo/kawa are in scope, not just the tag's direct children. An excluded subtree stays
// excluded all the way down: the lens-flare dirs hold their generators one level further in.
//
fn collect_precipitation_at(node: &ChunkNode<'_>) -> Vec<WeatherGenerator> {
    fn walk(node: &ChunkNode<'_>, owned: bool, out: &mut Vec<WeatherGenerator>) {
        for child in &node.children {
            let c = &child.chunk;
            if !child.children.is_empty() || c.kind == ChunkKind::Rmp as u8 {
                walk(child, owned || owned_elsewhere(c.name), out);
                continue;
            }
            if owned
                || ffxi_dat::kind::ChunkKind::from_u8(c.kind)
                    != Some(ffxi_dat::kind::ChunkKind::Generator)
            {
                continue;
            }
            if let Ok(Some(def)) = ParticleGeneratorDef::parse(c.data) {
                if is_precipitation(c.name, &def) {
                    out.push(WeatherGenerator {
                        name: c.name,
                        directory: node.chunk.name,
                        def,
                        offset: c.offset,
                    });
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(node, false, &mut out);
    out
}

#[cfg(test)]
fn collect_precipitation(node: &ChunkNode<'_>) -> Vec<([u8; 4], ParticleGeneratorDef)> {
    collect_precipitation_at(node)
        .into_iter()
        .map(|generator| (generator.name, generator.def))
        .collect()
}

/// Whether the shelter gate keeps `def` from running while the player stands on
/// a sheltered floor.
///
/// Rule from the reference weather activation path (Bead kuluu-next-fk50.65): a
/// generator whose setup dword has 0x04000000 (`camera_attached_base`) is always
/// gated. One with 0x4 (`follow_camera`) is gated unless it is persistent, which
/// means continuous or a zero life.
fn shelter_gated(def: &ParticleGeneratorDef) -> bool {
    let persistent = def.continuous || def.max_life_frames == 0.0;
    def.camera_attached_base || (def.follow_camera && !persistent)
}

/// A shelter-gated weather generator and the mesh entity of its current run.
struct GatedGenerator {
    generator: WeatherGenerator,
    /// The mesh bound when the set was built, kept to restart the generator.
    mesh: ZoneMeshLookup,
    entity: Option<Entity>,
}

/// The running generators of one `weat/<tag>` container.
struct WeatherGeneratorSet {
    /// The container the generators come from, after the `suny` fallback.
    container: WeatherTypeId,
    entities: Vec<Entity>,
    gated: Vec<GatedGenerator>,
    /// The container's assets, kept to restart gated generators.
    assets: Arc<ActionAssets>,
}

impl WeatherGeneratorSet {
    fn live_entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.entities
            .iter()
            .copied()
            .chain(self.gated.iter().filter_map(|g| g.entity))
    }

    fn despawn(self, commands: &mut Commands) {
        for e in self.live_entities() {
            commands.entity(e).try_despawn();
        }
    }
}

/// The weather generators of every weather with a share of the sky.
///
/// A weather change starts the incoming container's generators at once and keeps the
/// outgoing ones emitting at full rate. The element alpha of each generator that authors
/// the weather-weight updater follows its weather's [`WeatherTransition`] weight. When the incoming weather settles, the outgoing sets are
/// removed with their live elements
/// (docs/weather-generator-transition-observations-20261129.json).
#[derive(Resource, Default)]
pub struct WeatherParticles {
    /// The zone DAT and global-effect arrival the sets were built for.
    loaded: Option<(Option<u32>, bool)>,
    /// The container each requested tag resolved to; `None` when the zone ships neither the
    /// tag nor the fallback. Kept so a tag is read from the DAT once per zone.
    resolved: HashMap<WeatherTypeId, Option<WeatherTypeId>>,
    sets: Vec<WeatherGeneratorSet>,
    /// The place code of the collision object under the player. The reference
    /// stores this bit as its weather shelter flag every frame.
    sheltered: bool,
}

impl WeatherParticles {
    /// The launcher backdrop mirrors its own zone into `SceneState`, so the key does not
    /// reliably pass through `None` between logout and the next zone-in; without this the
    /// guard can still match after `OnExit(InGame)` despawned every entity it names.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    fn despawn_all(&mut self, commands: &mut Commands) {
        for set in self.sets.drain(..) {
            set.despawn(commands);
        }
    }

    /// Whether `weather` has a container in this zone without a running set. A weather
    /// whose set was removed after an earlier fade is built again when it returns.
    fn needs_build(&self, weather: WeatherTypeId) -> bool {
        match self.resolved.get(&weather) {
            None => true,
            Some(None) => false,
            Some(Some(container)) => !self.sets.iter().any(|set| set.container == *container),
        }
    }

    /// Removes and returns the sets whose container no longer appears in `weights`.
    ///
    /// Membership, not a positive weight, keeps a set: an incoming weather holds weight 0
    /// on its first frame, and the transition drops outgoing weathers once the fade settles.
    fn take_dropped(&mut self, weights: &HashMap<WeatherTypeId, f32>) -> Vec<WeatherGeneratorSet> {
        let (live, dropped) = std::mem::take(&mut self.sets)
            .into_iter()
            .partition(|set| weights.contains_key(&set.container));
        self.sets = live;
        dropped
    }

    /// The summed transition weight of each container. Two tags that fall back to the
    /// same container share one set.
    fn container_weights(&self, transition: &WeatherTransition) -> HashMap<WeatherTypeId, f32> {
        let mut weights = HashMap::new();
        for (weather, weight) in transition.weights() {
            if let Some(Some(container)) = self.resolved.get(&weather) {
                *weights.entry(*container).or_insert(0.0) += weight;
            }
        }
        weights
    }
}

/// The resources every weather generator spawn needs.
#[derive(SystemParam)]
struct GeneratorSpawner<'w, 's> {
    global: Option<Res<'w, crate::scheduler_runtime::GlobalEffectDir>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    mats: ResMut<'w, Assets<crate::ffxi_particle_material::FfxiParticleMaterial>>,
    images: ResMut<'w, Assets<Image>>,
    sim: ResMut<'w, ParticleSimulator>,
    commands: Commands<'w, 's>,
}

impl GeneratorSpawner<'_, '_> {
    fn spawn(
        &mut self,
        generator: &WeatherGenerator,
        mesh: &ZoneMeshLookup,
        assets: &ActionAssets,
    ) -> Option<Entity> {
        let WeatherGenerator { name, def, .. } = generator;
        let bp = def.base_position;
        let origin = if def.camera_relative {
            // Placeholder: track_weather_particles rewrites it from the camera before the first
            // mesh rebuild.
            Vec3::ZERO
        } else {
            mzb_to_bevy(WireVec3 {
                x: bp[0],
                y: bp[1],
                z: bp[2],
            })
        };
        let opts = ZoneGeneratorOptions {
            directory: generator.directory,
            camera_relative: def.camera_relative,
            // Every generator here sits under the weat/ container, which thins its emission.
            weather_container: true,
            name: Some(*name),
            ..Default::default()
        };
        let entity = spawn_bound_zone_particle_generator(
            *def,
            mesh,
            assets,
            self.global.as_ref().map(|g| &g.assets),
            origin,
            opts,
            &mut self.meshes,
            &mut self.mats,
            &mut self.images,
            &mut self.sim,
            &mut self.commands,
        );
        if entity.is_none() {
            debug!(
                "weather_particles: {} has no resolvable mesh {} ({})",
                String::from_utf8_lossy(name),
                String::from_utf8_lossy(&def.mesh_id),
                mesh.describe(),
            );
        }
        entity
    }
}

/// Config > Misc. Weather Effects OFF stops the weather effects; the weather
/// state is untouched. A running event can hold the factor at full whatever Config says.
fn effects_off(setting: Option<u16>, held: bool) -> bool {
    !held && setting == Some(0)
}

/// Whether the weather factor is zero now. The precipitation here and the weather
/// sky sheets in `zone_clouds.rs` share it: the reference gates every generator
/// below a `weat` directory on that factor, and draws none while it is zero.
pub(crate) fn weather_factor_zero(
    values: Option<&kuluu_render_core::config_values::ConfigFieldValues>,
    cutscene: Option<&kuluu_render_core::cutscene_mode::CutsceneMode>,
) -> bool {
    let held = cutscene.is_some_and(|mode| mode.weather_factor_held);
    let setting = values.map(|v| v.get_or(WEATHER_EFFECTS, WEATHER_EFFECTS_INITIAL));
    effects_off(setting, held)
}

/// Builds the generator set of every weather with a share of the sky, removes the sets
/// whose weather has dropped out, and applies each set's weight.
///
/// Debug gate (Debug menu Weather row): while off, despawn every set and drop the load key
/// so re-enabling rebuilds the sets for whatever weather is active then.
fn sync_weather_particles(
    scene_state: Res<SceneState>,
    transition: Res<WeatherTransition>,
    panels: Res<kuluu_render_core::debug_panels::HudPanels>,
    (values, cutscene): (
        Option<Res<kuluu_render_core::config_values::ConfigFieldValues>>,
        Option<Res<kuluu_render_core::cutscene_mode::CutsceneMode>>,
    ),
    mut store: ResMut<WeatherParticles>,
    mut spawner: GeneratorSpawner,
    dats: Res<ZoneDats>,
) {
    if panels.weather_off || weather_factor_zero(values.as_deref(), cutscene.as_deref()) {
        store.despawn_all(&mut spawner.commands);
        store.clear();
        return;
    }

    let file_id = effective_zone_file_id(&scene_state.snapshot);
    // The global effect dir loads off-thread, so the key carries its arrival: a set built before
    // it lands is missing every generator whose sheet lives there and has to be rebuilt once.
    let key = (file_id, spawner.global.is_some());
    if store.loaded != Some(key) {
        // OnExit(InGame) does not fire on a zone warp, so the previous zone's sets are
        // despawned explicitly here.
        store.despawn_all(&mut spawner.commands);
        store.resolved.clear();
        store.loaded = Some(key);
    }

    let missing: Vec<WeatherTypeId> = transition
        .weights()
        .map(|(weather, _)| weather)
        .filter(|weather| store.needs_build(*weather))
        .collect();
    // Until the DAT lands, its weathers stay missing.
    if let Poll::Ready(dat) = dats.poll(file_id) {
        if !missing.is_empty() {
            let _work = MainThreadWork::start("weather_particles", file_id);
            build_weather_sets(&mut store, &missing, dat.as_deref(), &mut spawner);
        }
    }

    let weights = store.container_weights(&transition);
    for set in store.take_dropped(&weights) {
        set.despawn(&mut spawner.commands);
    }
    for set in &store.sets {
        let weight = weights[&set.container].min(1.0);
        for entity in set.live_entities() {
            spawner.sim.set_generator_weather_weight(entity, weight);
        }
    }
}

/// Resolves each tag in `weathers` to its container and starts the generators of every
/// container that has no set yet.
fn build_weather_sets(
    store: &mut WeatherParticles,
    weathers: &[WeatherTypeId],
    dat: Option<&ZoneDat>,
    spawner: &mut GeneratorSpawner,
) {
    let file_id = dat.map(ZoneDat::file_id);
    let resources = dat.map(ZoneDat::tree);
    let tree = dat.map(|dat| ffxi_dat::chunk::walk_tree(dat.bytes()));
    for &weather in weathers {
        let weat = tree.as_ref().and_then(|t| find_weat_type(t, weather));
        let container = weat.map(|dir| dir.chunk.name);
        store.resolved.insert(weather, container);
        let (Some(weat), Some(container)) = (weat, container) else {
            continue;
        };
        if store.sets.iter().any(|set| set.container == container) {
            continue;
        }
        let defs = collect_precipitation_at(weat);
        let (_schedulers, assets, _cameras) = parse_action_tree(weat);
        let assets = Arc::new(assets);
        let Some(resources) = resources else {
            continue;
        };
        let mut set = WeatherGeneratorSet {
            container,
            entities: Vec::new(),
            gated: Vec::new(),
            assets: assets.clone(),
        };
        for generator in &defs {
            let WeatherGenerator {
                name, def, offset, ..
            } = generator;
            let global = spawner.global.as_deref();
            let scopes = ResourceScopes {
                local: resources,
                global: global.and_then(|g| g.resource_tree.as_deref()),
            };
            let mesh = link_zone_mesh_at(&scopes, *offset, def, &assets, global.map(|g| &g.assets));
            debug!(
                "weather_particles: DAT {file_id:?} {} '{}' -> {}",
                resources.node_at_offset(*offset).map_or_else(
                    || String::from_utf8_lossy(name).into_owned(),
                    |n| resources.path(n)
                ),
                String::from_utf8_lossy(&def.mesh_id),
                mesh.describe(),
            );
            if shelter_gated(def) {
                let entity = if store.sheltered {
                    None
                } else {
                    spawner.spawn(generator, &mesh, &assets)
                };
                set.gated.push(GatedGenerator {
                    generator: *generator,
                    mesh,
                    entity,
                });
            } else if let Some(e) = spawner.spawn(generator, &mesh, &assets) {
                set.entities.push(e);
            }
        }
        info!(
            "weather_particles: DAT {file_id:?} weat/{} → {}/{} generator(s), {} shelter-gated",
            String::from_utf8_lossy(&container),
            set.live_entities().count(),
            defs.len(),
            set.gated.len(),
        );
        store.sets.push(set);
    }
}

/// Follows the player's place code and starts or stops the shelter-gated
/// generators when it changes.
///
/// Entering shelter stops emission and lets live particles play out. Leaving it
/// starts a new run. The reference does not tag gate-started generators with
/// their weather, so it leaves them running across a weather change until the
/// next zone-in; Kuluu removes them with their weather's set instead.
fn track_weather_shelter(
    collision: Option<Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>>,
    q_self: Query<&GlobalTransform, With<kuluu_render_core::components::IsSelf>>,
    mut store: ResMut<WeatherParticles>,
    mut spawner: GeneratorSpawner,
) {
    let sheltered = q_self.iter().next().is_some_and(|feet| {
        collision
            .as_ref()
            .is_some_and(|c| c.place_code_at(feet.translation()))
    });
    if sheltered == store.sheltered {
        return;
    }
    store.sheltered = sheltered;
    for set in &mut store.sets {
        for gated in &mut set.gated {
            if sheltered {
                if let Some(entity) = gated.entity.take() {
                    spawner.sim.stop_generator_drawn_by(entity);
                }
            } else if gated.entity.is_none() {
                gated.entity = spawner.spawn(&gated.generator, &gated.mesh, &set.assets);
            }
        }
    }
}

fn track_weather_particles(
    cam: Query<&GlobalTransform, With<kuluu_render_gfx::weather::ZoneViewCamera>>,
    mut sim: ResMut<ParticleSimulator>,
) {
    let Some(cam) = cam.iter().next() else {
        return;
    };
    sim.set_camera_relative_origins(cam.translation(), cam.rotation());
}

pub const WEATHER_EFFECTS: kuluu_render_core::config_values::ConfigKey =
    kuluu_render_core::config_values::ConfigKey::new("weather_effects");
/// The Misc. page opens on ON.
pub const WEATHER_EFFECTS_INITIAL: u16 = 1;

pub struct WeatherParticlesPlugin;

impl Plugin for WeatherParticlesPlugin {
    fn build(&self, app: &mut App) {
        require_zone_dats(app);
        app.init_resource::<WeatherParticles>().add_systems(
            Update,
            (
                track_weather_shelter,
                sync_weather_particles,
                track_weather_particles,
            )
                .chain()
                .after(ZoneDatSet)
                // The sets follow the transition weights, which advance in this set.
                .after(WeatherTransitionSet)
                // The simulator bakes each generator's world positions into its mesh, so the
                // camera-relative origins have to land before it rebuilds.
                .before(crate::particle_sim::sync_particle_meshes),
        );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ffxi_dat::zone_dat::ZONE_DAT_TABLE;
    use kuluu_render_core::test_support::zone_dat;

    // La Theine Plateau. Its weat/rain is the reference set: one camera-following curtain
    // (`~1ra`), one camera-following mist puff (`rai2`), six placed mist patches (`~1r1..6`) and
    // five placed ground splashes (`~1h1..5`) — plus a cld2/~4cl canopy pair that belongs to
    // zone_clouds and must not appear here.
    const LA_THEINE_ZONE_DAT: u32 = 202;

    // Every Generator chunk anywhere under weat/, whatever its weather tag — the set no other
    // module may claim.
    pub(crate) fn weat_generator_names(bytes: &[u8]) -> Vec<[u8; 4]> {
        fn walk(node: &ChunkNode<'_>, in_weat: bool, out: &mut Vec<[u8; 4]>) {
            for child in &node.children {
                let c = &child.chunk;
                if !child.children.is_empty() || c.kind == ChunkKind::Rmp as u8 {
                    walk(child, in_weat || c.name == WEAT_DIR, out);
                    continue;
                }
                if in_weat
                    && ffxi_dat::kind::ChunkKind::from_u8(c.kind)
                        == Some(ffxi_dat::kind::ChunkKind::Generator)
                {
                    out.push(c.name);
                }
            }
        }
        let mut out = Vec::new();
        walk(&ffxi_dat::chunk::walk_tree(bytes), false, &mut out);
        out
    }

    #[test]
    fn a_held_weather_factor_keeps_the_emitters_on() {
        assert!(effects_off(Some(0), false));
        assert!(!effects_off(Some(0), true));
        assert!(!effects_off(Some(1), false));
        assert!(!effects_off(None, false));
    }

    #[test]
    fn real_dat_la_theine_rain_set() {
        let Some(bytes) = zone_dat(LA_THEINE_ZONE_DAT) else {
            return;
        };
        let tree = ffxi_dat::chunk::walk_tree(&bytes);
        let weat = find_weat_type(&tree, *b"rain").expect("La Theine ships weat/rain");
        let defs = collect_precipitation(weat);
        let names: Vec<String> = defs
            .iter()
            .map(|(n, _)| String::from_utf8_lossy(n).into_owned())
            .collect();

        assert!(
            names.iter().any(|n| n == "~1ra"),
            "curtain missing: {names:?}"
        );
        assert!(
            names.iter().any(|n| n == "~1h1"),
            "splash missing: {names:?}"
        );
        assert!(names.iter().any(|n| n == "~1r6"), "mist missing: {names:?}");
        assert_eq!(defs.len(), 13, "{names:?}");

        // The two life==0 sheets in the same directory are canopies, not precipitation:
        // cld2 is zone_clouds', and ~4cl is drawn by nobody yet (kuluu-zi3t).
        for canopy in ["cld2", "~4cl"] {
            assert!(!names.iter().any(|n| n == canopy), "{canopy} claimed here");
        }
    }

    // Eastern Altepa Desert's Heat Wave set. `ka01` links the untextured `dryw` mesh as a
    // distortion-model element; the reference draws no mesh for it, so it must arrive flagged.
    const EASTERN_ALTEPA_ZONE_DAT: u32 = 214;

    #[test]
    fn real_dat_heat_wave_haze_mesh_is_a_distortion_model() {
        let Some(bytes) = zone_dat(EASTERN_ALTEPA_ZONE_DAT) else {
            return;
        };
        let tree = ffxi_dat::chunk::walk_tree(&bytes);
        let weat = find_weat_type(&tree, *b"heat").expect("Eastern Altepa ships weat/heat");
        let defs = collect_precipitation(weat);
        let haze = defs
            .iter()
            .find(|(n, _)| n == b"ka01")
            .map(|(_, d)| d)
            .expect("ka01 is an auto-run timed generator");
        assert_eq!(&haze.mesh_id, b"dryw");
        assert!(haze.distortion_model);
        assert!(
            defs.iter()
                .filter(|(n, _)| n != b"ka01")
                .all(|(_, d)| !d.distortion_model),
            "only ka01 is a distortion model"
        );
    }

    // Valkurm Dunes carries the dust storm: a single camera-attached batched sheet whose `hit3`
    // sprite sheet ships nowhere in the zone DAT at all — it lives in the global effect dir at
    // syst/effe/hit3. The zone-local assets alone drop the generator and the storm renders with
    // sound and no particles.
    const VALKURM_DUNES_ZONE_DAT: u32 = 203;

    #[test]
    fn the_shelter_gate_takes_camera_sheets_and_timed_camera_followers() {
        let timed = ParticleGeneratorDef {
            auto_run: true,
            max_life_frames: 90.0,
            ..Default::default()
        };
        assert!(!shelter_gated(&timed), "a placed emitter keeps running");
        let sheet = ParticleGeneratorDef {
            camera_attached_base: true,
            ..timed
        };
        assert!(shelter_gated(&sheet));
        let curtain = ParticleGeneratorDef {
            follow_camera: true,
            ..timed
        };
        assert!(shelter_gated(&curtain));
        for persistent in [
            ParticleGeneratorDef {
                continuous: true,
                ..curtain
            },
            ParticleGeneratorDef {
                max_life_frames: 0.0,
                ..curtain
            },
        ] {
            assert!(
                !shelter_gated(&persistent),
                "persistent followers keep running"
            );
        }
    }

    #[test]
    fn a_late_dat_and_a_later_weather_both_resolve() {
        use kuluu_render_gfx::zone_dat::{app_awaiting_a_dat, land_empty_dat};
        let mut transition = WeatherTransition::default();
        transition.snap(*b"fine");
        let mut app = app_awaiting_a_dat();
        app.insert_resource(transition)
            .init_resource::<kuluu_render_core::debug_panels::HudPanels>()
            .init_resource::<WeatherParticles>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<crate::ffxi_particle_material::FfxiParticleMaterial>>()
            .init_resource::<ParticleSimulator>()
            .add_systems(Update, sync_weather_particles);
        app.update();
        let resolved = |app: &App, weather: WeatherTypeId| {
            let store = app.world().resource::<WeatherParticles>();
            store.resolved.contains_key(&weather)
        };
        assert!(!resolved(&app, *b"fine"));
        land_empty_dat(&mut app);
        assert!(resolved(&app, *b"fine"));
        app.world_mut()
            .resource_mut::<WeatherTransition>()
            .snap(*b"rain");
        app.update();
        assert!(resolved(&app, *b"rain"));
    }

    // Reference observation: this zone's `fis1` sheets move along the point lists `sak1` to
    // `sak4` (docs/parity-scorecard/world-render.2.json).
    #[test]
    fn weather_generators_resolve_their_point_lists_in_their_own_directory() {
        const CEIZAK_BATTLEGROUNDS: u16 = 261;
        let Some(bytes) =
            ffxi_dat::zone_dat::zone_id_to_mzb_file_id(CEIZAK_BATTLEGROUNDS).and_then(zone_dat)
        else {
            return;
        };
        let tree = ffxi_dat::chunk::walk_tree(&bytes);
        let weat = find_weat_type(&tree, *b"fine").expect("the zone ships a fine or suny set");
        let (_schedulers, assets, _cameras) = parse_action_tree(weat);
        let on_paths: Vec<WeatherGenerator> = collect_precipitation_at(weat)
            .into_iter()
            .filter(|generator| generator.def.point_list_position.is_some())
            .collect();
        assert!(!on_paths.is_empty());
        for generator in on_paths {
            let (_, path) = generator.def.point_list_position.unwrap();
            assert!(
                assets
                    .point_lists
                    .contains_key(&(generator.directory, path)),
                "{} in {} has no path {}",
                String::from_utf8_lossy(&generator.name),
                String::from_utf8_lossy(&generator.directory),
                String::from_utf8_lossy(&path),
            );
        }
    }

    #[test]
    fn entering_shelter_stops_the_gated_run_and_leaving_restarts_it() {
        let mut block = kuluu_render_gfx::dat_mzb::ground_tests::slab_block(&[(0.0, Vec3::Y)]);
        block.tri_place_code = vec![true, true];
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<crate::ffxi_particle_material::FfxiParticleMaterial>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<ParticleSimulator>()
            .insert_resource(kuluu_render_gfx::dat_mzb::MzbCollisionGeometry::from_block(
                block,
            ))
            .init_resource::<WeatherParticles>()
            .add_systems(Update, track_weather_shelter);
        let run = app.world_mut().spawn_empty().id();
        {
            let mut store = app.world_mut().resource_mut::<WeatherParticles>();
            store.sets.push(WeatherGeneratorSet {
                container: *b"dust",
                entities: Vec::new(),
                gated: vec![GatedGenerator {
                    generator: WeatherGenerator {
                        name: *b"~1du",
                        directory: *b"dust",
                        def: ParticleGeneratorDef::default(),
                        offset: 0,
                    },
                    mesh: ZoneMeshLookup::NotCovered,
                    entity: Some(run),
                }],
                assets: Arc::new(ActionAssets::default()),
            });
        }
        let player = app
            .world_mut()
            .spawn((
                kuluu_render_core::components::IsSelf,
                GlobalTransform::default(),
            ))
            .id();
        app.update();
        let store = app.world().resource::<WeatherParticles>();
        assert!(store.sheltered);
        assert_eq!(store.sets[0].gated[0].entity, None, "shelter ends the run");

        // Off the slab's footprint, nothing is under the player.
        app.world_mut()
            .entity_mut(player)
            .insert(GlobalTransform::from_translation(Vec3::new(
                500.0, 0.0, 500.0,
            )));
        app.update();
        let store = app.world().resource::<WeatherParticles>();
        assert!(!store.sheltered, "leaving shelter re-arms the gate");
    }

    // An incoming weather holds weight 0 on the frame its fade starts. Its set must survive
    // that frame; the outgoing set goes only when the transition drops its weather.
    #[test]
    fn a_fading_in_set_survives_its_zero_weight_frame() {
        let (snow, bliz) = (*b"snow", *b"bliz");
        let set = |container| WeatherGeneratorSet {
            container,
            entities: Vec::new(),
            gated: Vec::new(),
            assets: Arc::new(ActionAssets::default()),
        };
        let mut store = WeatherParticles::default();
        store.resolved.insert(snow, Some(snow));
        store.resolved.insert(bliz, Some(bliz));
        store.sets = vec![set(snow), set(bliz)];

        let mut transition = WeatherTransition::default();
        transition.snap(snow);
        transition.begin(bliz, 0.0, 10.0);
        let weights = store.container_weights(&transition);
        assert_eq!(weights[&bliz], 0.0);
        assert!(store.take_dropped(&weights).is_empty());
        assert_eq!(store.sets.len(), 2);

        transition.advance(10.0);
        let dropped = store.take_dropped(&store.container_weights(&transition));
        assert_eq!(
            dropped.iter().map(|s| s.container).collect::<Vec<_>>(),
            [snow]
        );
        assert_eq!(store.sets[0].container, bliz);

        // Snow returns later in the same zone: its set was removed, so it is built again.
        assert!(store.needs_build(snow));
        assert!(!store.needs_build(bliz));
        store.resolved.insert(*b"none", None);
        assert!(
            !store.needs_build(*b"none"),
            "a tag the zone lacks is not re-read"
        );
    }

    // The setup dwords the reference trial read (Bead kuluu-next-fk50.65): the sand and blizzard
    // sheets carry 0x04000000, the tornado columns do not.
    #[test]
    fn real_dat_sand_and_blizzard_sheets_are_shelter_gated() {
        for (zone, tag, gated, open) in [
            (114, *b"sand", &[*b"~1du"][..], &[*b"trd1"][..]),
            (111, *b"bliz", &[*b"~1s1", *b"~1s2"][..], &[][..]),
        ] {
            let file = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(zone), None).unwrap();
            let Some(bytes) = zone_dat(file) else {
                return;
            };
            let tree = ffxi_dat::chunk::walk_tree(&bytes);
            let weat = find_weat_type(&tree, tag).expect("weather set");
            assert_eq!(weat.chunk.name, tag);
            let defs = collect_precipitation(weat);
            let def = |name: &[u8; 4]| {
                defs.iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, d)| *d)
                    .unwrap_or_else(|| panic!("{} in zone {zone}", String::from_utf8_lossy(name)))
            };
            for name in gated {
                assert!(
                    shelter_gated(&def(name)),
                    "{}",
                    String::from_utf8_lossy(name)
                );
            }
            for name in open {
                assert!(
                    !shelter_gated(&def(name)),
                    "{}",
                    String::from_utf8_lossy(name)
                );
            }
        }
    }

    // The reference census (docs/weather-generator-transition-observations-20261129.json):
    // every generator in zone 111 weat/bliz and weat/snow authors the weather-weight updater.
    #[test]
    fn real_dat_beaucedine_weather_generators_follow_the_weather_weight() {
        let file = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(111), None).unwrap();
        let Some(bytes) = zone_dat(file) else {
            return;
        };
        let tree = ffxi_dat::chunk::walk_tree(&bytes);
        for tag in [*b"bliz", *b"snow"] {
            let defs = collect_precipitation(find_weat_type(&tree, tag).expect("weather set"));
            assert!(!defs.is_empty());
            for (name, def) in &defs {
                assert!(def.weather_weighted, "{}", String::from_utf8_lossy(name));
            }
        }
    }

    #[test]
    fn real_dat_dust_storm_sheet_lives_in_the_global_effect_dir() {
        let Some(bytes) = zone_dat(VALKURM_DUNES_ZONE_DAT) else {
            return;
        };
        let tree = ffxi_dat::chunk::walk_tree(&bytes);
        let Some(weat) = find_weat_type(&tree, *b"dust") else {
            return;
        };
        if weat.chunk.name != *b"dust" {
            return;
        }
        let defs = collect_precipitation(weat);
        let names: Vec<String> = defs
            .iter()
            .map(|(n, _)| String::from_utf8_lossy(n).into_owned())
            .collect();
        assert_eq!(names, ["~1du"], "{names:?}");
        let dust = defs[0].1;
        assert!(dust.camera_attached_base && !dust.follow_camera);
        assert_eq!(&dust.mesh_id, b"hit3");

        let (_s, scoped, _) = parse_action_tree(weat);
        let (_s, whole, _) = crate::scheduler_runtime::parse_action_bytes(&bytes);
        for zone_tier in [&scoped, &whole] {
            assert!(!zone_tier.sprite_sheets.contains_key(b"hit3"));
            assert!(!zone_tier.mmbs.contains_key(b"hit3"));
        }

        let Some(global) = zone_dat(crate::scheduler_runtime::GLOBAL_EFFECT_DIR_FILE_ID) else {
            return;
        };
        let (_s, global, _) = crate::scheduler_runtime::parse_action_bytes(&global);
        assert!(
            global.sprite_sheets.contains_key(b"hit3"),
            "the dust sheet resolves only against the global effect dir"
        );
        // The alpha and time-of-day tint curves stay zone-local, so the two tiers have to be
        // searched per link, not picked once for the whole generator.
        assert!(scoped.keyframes.contains_key(b"kdus"));
        assert!(!global.keyframes.contains_key(b"kdus"));
    }

    // Chunk ids repeat across weat/<tag> subtrees inside one DAT, so resolving assets against the
    // whole file binds the wrong mesh. Scoping to the tag's own subtree is what keeps the rain
    // curtain pointing at the rain sprite sheet.
    #[test]
    fn real_dat_weather_assets_are_tag_scoped() {
        let Some(bytes) = zone_dat(LA_THEINE_ZONE_DAT) else {
            return;
        };
        let tree = ffxi_dat::chunk::walk_tree(&bytes);
        let weat = find_weat_type(&tree, *b"rain").unwrap();
        let (_s, scoped, _) = parse_action_tree(weat);
        let (_s, whole, _) = crate::scheduler_runtime::parse_action_bytes(&bytes);
        assert!(scoped.sprite_sheets.contains_key(b"rain"));
        assert!(
            scoped.particle_defs.len() < whole.particle_defs.len(),
            "tag-scoped assets must be a strict subset of the DAT's"
        );
    }

    // The lens-flare chain hangs its generators below `lf0*`/`lens`, not directly inside them, so
    // the exclusion has to survive the descent. Drawing them here would put lens_flare.rs's
    // screen-space chain into the world a second time.
    #[test]
    fn real_dat_lens_flare_subtrees_are_never_claimed() {
        fn flare_generators(node: &ChunkNode<'_>, inside: bool, out: &mut Vec<[u8; 4]>) {
            for child in &node.children {
                let c = &child.chunk;
                if !child.children.is_empty() || c.kind == ChunkKind::Rmp as u8 {
                    flare_generators(child, inside || owned_elsewhere(c.name), out);
                    continue;
                }
                if inside
                    && ffxi_dat::kind::ChunkKind::from_u8(c.kind)
                        == Some(ffxi_dat::kind::ChunkKind::Generator)
                {
                    out.push(c.name);
                }
            }
        }

        if ffxi_dat::archive::open_test_install().is_none() {
            return;
        }
        let mut checked = 0;
        for &(_zone, file_id) in ZONE_DAT_TABLE {
            let Some(bytes) = zone_dat(file_id) else {
                continue;
            };
            let tree = ffxi_dat::chunk::walk_tree(&bytes);
            for tag in [*b"rain", *b"squl", *b"snow", *b"bliz", *b"thdr", *b"bolt"] {
                let Some(weat) = find_weat_type(&tree, tag) else {
                    continue;
                };
                let mut flares = Vec::new();
                flare_generators(weat, false, &mut flares);
                if flares.is_empty() {
                    continue;
                }
                checked += 1;
                for (name, _) in collect_precipitation(weat) {
                    assert!(
                        !flares.contains(&name),
                        "DAT {file_id} weat/{}: claimed lens-flare generator {}",
                        String::from_utf8_lossy(&tag),
                        String::from_utf8_lossy(&name)
                    );
                }
            }
            if checked > 20 {
                break;
            }
        }
        assert!(
            checked > 0,
            "no precipitation tag ships a lens-flare subtree"
        );
    }

    // Every precipitation weather must resolve to a non-empty set somewhere, or deleting the
    // hand-authored placeholder would leave that weather with no visible precipitation at all.
    #[test]
    fn real_dat_every_precipitation_tag_ships_generators() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut found: Vec<WeatherTypeId> = Vec::new();
        for &(_zone, file_id) in ZONE_DAT_TABLE {
            let Ok(loc) = root.resolve(file_id) else {
                continue;
            };
            let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
                continue;
            };
            let tree = ffxi_dat::chunk::walk_tree(&bytes);
            for tag in [*b"rain", *b"squl", *b"snow", *b"bliz", *b"thdr", *b"bolt"] {
                if found.contains(&tag) {
                    continue;
                }
                // find_weat_type falls back to `suny`; only an exact hit proves the tag ships.
                let Some(weat) = find_weat_type(&tree, tag) else {
                    continue;
                };
                if weat.chunk.name == tag && !collect_precipitation(weat).is_empty() {
                    found.push(tag);
                }
            }
            if found.len() == 6 {
                return;
            }
        }
        panic!("weather tags with no precipitation generators anywhere: {found:?}");
    }
}
