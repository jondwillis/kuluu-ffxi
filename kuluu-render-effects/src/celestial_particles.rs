#![cfg(not(target_arch = "wasm32"))]

use std::collections::HashMap;
use std::sync::Arc;
use std::task::Poll;

use bevy::prelude::*;
use ffxi_dat::chunk::ChunkNode;
use ffxi_dat::particle_gen::{AttachType, ParticleGeneratorDef, ParticleMeshKind};
use ffxi_dat::weather::{WeatSet, WeatherTypeId};
use ffxi_dat::ChunkKind;

use crate::particle_sim::{
    spawn_bound_zone_particle_generator, spawn_zone_particle_generator, CelestialClock,
    ParticleSimulator, ZoneGeneratorOptions,
};
use crate::scheduler_runtime::{parse_action_tree, ActionAssets};
use crate::zone_clouds::CLOUD_CANOPY_GENERATOR_NAMES;
use ffxi_dat::weather::find_weat_set;
use kuluu_render_core::snapshot::{effective_zone_file_id, SceneState};
use kuluu_render_gfx::action_assets::{EffectFileLoad, GlobalEffectDir};
use kuluu_render_gfx::mesh_link::{link_zone_mesh_at, ResourceScopes};
use kuluu_render_gfx::sun_moon::{
    moon_phase_frame, vana_day_index, DatCelestials, VanaSky, ZoneCelestial,
};
use kuluu_render_gfx::weather_transition::{SetShare, WeatherTransition, WeatherTransitionSet};
use kuluu_render_gfx::zone_dat::{
    require_zone_dats, MainThreadWork, ZoneDat, ZoneDatJob, ZoneDatSet, ZoneDats,
};

// The reference draws the sun-attached billboards 1000 and the moon-attached ones 900 from the
// camera (draw-log translations at Selbina, every hour). Riding those spheres keeps each
// billboard's on-screen size set by the generator's own scale and mesh, so there is no
// disc-radius constant on our side.
pub const SUN_DISTANCE: f32 = 1000.0;
pub const MOON_DISTANCE: f32 = 900.0;

// The DAT weather set is the baseline sun and moon: at Selbina the reference draws the `sun1` glow
// dome at every hour and the moon and `kasa` quads at night, and no other disc. The weather tree
// supplies the glow dome (`suns`/`moon`, BillBoardType::Camera), the moon sprite sheet and the
// lunar halo. Where a zone authors a sun disc it is a small-scale `suns` generator in the same set
// (file 104 `weat/fine/sun2`, init_scale 2.0); f_ro's disc comes from the screen-space lens-flare
// chain instead.

// The celestial sets of every weather the transition still draws. A weather change keeps the
// outgoing set alive, faded by its weight, beside the incoming one; a zone change replaces
// them all at once.
#[derive(Resource, Default)]
pub struct CelestialParticles {
    // The zone DAT the sets came from; `None` until the first sync.
    file_id: Option<Option<u32>>,
    // Requested weather tag -> the weat/<type> container it resolved to, `None` when the
    // DAT ships no sun/moon generators for it.
    resolved: HashMap<WeatherTypeId, Option<WeatherTypeId>>,
    // Resolved container -> its spawned generator entities.
    sets: HashMap<WeatherTypeId, Vec<Entity>>,
    // The parse of the weathers of one zone DAT that have no entry in `resolved` yet.
    job: ZoneDatJob<(u32, Vec<WeatherTypeId>), Vec<(WeatherTypeId, Option<CelestialSetDefs>)>>,
}

/// One weather's sun and moon generators, parsed in a job.
struct CelestialSetDefs {
    set: WeatherTypeId,
    defs: Vec<([u8; 4], ParticleGeneratorDef, usize)>,
    last_canopy: Option<usize>,
    assets: ActionAssets,
}

/// Parses each of `weathers`; `None` for one that ships no sun or moon generators.
fn read_celestial_sets(
    dat: &ZoneDat,
    weathers: Vec<WeatherTypeId>,
) -> Vec<(WeatherTypeId, Option<CelestialSetDefs>)> {
    let tree = ffxi_dat::chunk::walk_tree(dat.bytes());
    let mut whole = None;
    weathers
        .into_iter()
        .map(|weather| {
            let read = find_weat_set(&tree, weather).and_then(|found| {
                let defs = collect_celestial_defs_at(found.dir);
                if defs.is_empty() {
                    return None;
                }
                let whole = whole.get_or_insert_with(|| dat.whole_assets());
                Some(CelestialSetDefs {
                    set: found.dir.chunk.name,
                    defs,
                    last_canopy: last_canopy_offset(found.dir),
                    assets: scoped_celestial_assets(found, &tree, whole),
                })
            });
            (weather, read)
        })
        .collect()
}

impl CelestialParticles {
    /// The share of the sky each spawned container holds: the weight of the newest
    /// requested weather that resolves to it.
    fn set_shares(&self, transition: &WeatherTransition) -> HashMap<WeatherTypeId, SetShare> {
        transition.set_shares(|weather| self.resolved.get(&weather).copied().flatten())
    }

    fn entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.sets.values().flatten().copied()
    }
}

// Collect every Sun/Moon-attached generator under weat/<weather>/, at any depth: retail nests
// the moon's own set one level further (weat/<weather>/moon/{moon,kasa}) than the sun's
// (weat/<weather>/sun1).
#[cfg(test)]
pub(crate) fn collect_celestial_defs(
    weather_dir: &ffxi_dat::chunk::ChunkNode<'_>,
) -> Vec<([u8; 4], ParticleGeneratorDef)> {
    collect_celestial_defs_at(weather_dir)
        .into_iter()
        .map(|(name, def, _)| (name, def))
        .collect()
}

/// [`collect_celestial_defs`] with each generator chunk's DAT offset, where its resource links
/// start their search (`kuluu_render_gfx::mesh_link`).
fn collect_celestial_defs_at(
    weather_dir: &ffxi_dat::chunk::ChunkNode<'_>,
) -> Vec<([u8; 4], ParticleGeneratorDef, usize)> {
    fn walk(
        node: &ffxi_dat::chunk::ChunkNode<'_>,
        out: &mut Vec<([u8; 4], ParticleGeneratorDef, usize)>,
    ) {
        for child in &node.children {
            let c = &child.chunk;
            if !child.children.is_empty() || c.kind == ChunkKind::Rmp as u8 {
                walk(child, out);
                continue;
            }
            if ffxi_dat::kind::ChunkKind::from_u8(c.kind)
                != Some(ffxi_dat::kind::ChunkKind::Generator)
            {
                continue;
            }
            // A lens-flare generator is Sun-attached too, but it is drawn in screen space
            // from the projected sun position (research/xim ZoneDrawer.kt drawLensFlare) and is
            // owned by lens_flare.rs, not by this world-space path.
            if let Ok(Some(def)) = ParticleGeneratorDef::parse(c.data) {
                if matches!(def.attach_type, AttachType::Sun | AttachType::Moon) {
                    out.push((c.name, def, c.offset));
                }
            }
        }
    }

    let mut out = Vec::new();
    walk(weather_dir, &mut out);
    out
}

/// Marks a sun or moon generator that draws before the canopy sheets (see
/// `kuluu_render_gfx::skybox::SKY_SORT_DEPTH_UNDER_CANOPY`).
#[derive(Component)]
struct UnderCanopy;

// The DAT offset of the last canopy generator the set ships, `None` without a canopy.
fn last_canopy_offset(weather_dir: &ChunkNode<'_>) -> Option<usize> {
    weather_dir
        .children
        .iter()
        .filter(|c| {
            c.chunk.kind == ChunkKind::Generator as u8
                && CLOUD_CANOPY_GENERATOR_NAMES.contains(&c.chunk.name)
        })
        .map(|c| c.chunk.offset)
        .max()
}

// Keyframe, mesh and texture names repeat across weat/<weather> subtrees (Selbina's fine and
// mist both author `ksr1`). Keyframes and generators resolve in the set's own subtree first.
// Sprite sheets and textures resolve by name across the whole `weat` container, first match in
// file order (WeatSet). Static-mesh links bind by the DAT-tree rule instead (spawn_celestial_set).
// Links the container does not carry fall back to the whole file.
fn scoped_celestial_assets(
    set: WeatSet<'_>,
    tree: &ChunkNode<'_>,
    whole: &ActionAssets,
) -> ActionAssets {
    let (_schedulers, mut assets, _cameras) = parse_action_tree(set.dir);
    // parse_action_tree keeps the last chunk of each name. Feeding it the container's
    // resources in reverse file order makes the first chunk in file order win.
    let reversed = ChunkNode {
        chunk: set.dir.chunk,
        children: set.resources().into_iter().rev().cloned().collect(),
    };
    let (_schedulers, first_in_file, _cameras) = parse_action_tree(&reversed);
    take_weat_resources(&mut assets, first_in_file);
    assets.extend_missing_from(whole);
    assets.texture_links.widen_zone_local_halves(tree);
    assets.apply_d3m_load_context(EffectFileLoad::ZoneLoad);
    assets
}

/// [`scoped_celestial_assets`] of a set in the zone DAT `bytes`.
#[cfg(test)]
pub(crate) fn celestial_assets(set: WeatSet<'_>, bytes: &[u8]) -> ActionAssets {
    let (_schedulers, whole, _cameras) = crate::scheduler_runtime::parse_action_bytes(bytes);
    scoped_celestial_assets(set, &ffxi_dat::chunk::walk_tree(bytes), &whole)
}

// Replace the name-keyed mesh, sprite-sheet and texture maps that resolve_zone_mesh reads.
// The set's directory lies inside the container, so `first_in_file` holds every name the
// set's own maps hold.
fn take_weat_resources(assets: &mut ActionAssets, first_in_file: ActionAssets) {
    assets.d3ms = first_in_file.d3ms;
    assets.mmbs = first_in_file.mmbs;
    assets.sprite_sheets = first_in_file.sprite_sheets;
    assets.images = first_in_file.images;
    assets.images_by_name = first_in_file.images_by_name;
    assets.images_by_qualified_name = first_in_file.images_by_qualified_name;
}

// The celestial billboards hold a fixed on-screen size (they ride spheres of radius
// SUN_DISTANCE and MOON_DISTANCE around the camera) and their sheets are 4-bit-alpha DXT3
// (`dat-sky-alpha-histogram` on zone files 210/331), so they take the undithering converter the
// cloud canopy, star dome and moon material already use (kuluu-u5mm, kuluu-d9wv).
fn celestial_generator_options(name: [u8; 4]) -> ZoneGeneratorOptions {
    ZoneGeneratorOptions {
        resolve_alpha_dither: true,
        name: Some(name),
        ..Default::default()
    }
}

// A static-mesh link binds the MMB that the DAT-tree rule picks (`kuluu_render_gfx::mesh_link`
// step 5): the first MMB in the zone DAT with the found mesh's model name. Every weather's
// `suns` and `sun2` is model `sunsphere`, so one zone draws a single sun glow mesh in every
// weather. The reference drawlog shows Attohwa Chasm (DAT 107) drawing `clod/sun2` for the
// `fine` and `dust` suns and Selbina (DAT 348) drawing `suny/suns` for `fine`.
// The other link kinds keep the name-keyed lookup of `scoped_celestial_assets`.
fn spawn_celestial_set(
    assets: &ActionAssets,
    defs: &[([u8; 4], ParticleGeneratorDef, usize)],
    last_canopy: Option<usize>,
    scopes: Option<&ResourceScopes<'_>>,
    global: Option<&ActionAssets>,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<crate::ffxi_particle_material::FfxiParticleMaterial>,
    images: &mut Assets<Image>,
    sim: &mut ParticleSimulator,
    commands: &mut Commands,
) -> Vec<Entity> {
    defs.iter()
        .filter_map(|(name, def, offset)| {
            // Placeholder origin: track_celestial_bodies rewrites it from the camera before
            // the first mesh rebuild.
            let entity = match scopes.filter(|_| def.mesh_kind == ParticleMeshKind::StaticMesh) {
                Some(scopes) => spawn_bound_zone_particle_generator(
                    *def,
                    &link_zone_mesh_at(scopes, *offset, def, assets, global),
                    assets,
                    global,
                    Vec3::ZERO,
                    celestial_generator_options(*name),
                    meshes,
                    mats,
                    images,
                    sim,
                    commands,
                ),
                None => spawn_zone_particle_generator(
                    *def,
                    assets,
                    global,
                    Vec3::ZERO,
                    celestial_generator_options(*name),
                    meshes,
                    mats,
                    images,
                    sim,
                    commands,
                ),
            };
            let under_canopy = matches!(def.attach_type, AttachType::Sun | AttachType::Moon)
                && last_canopy.is_some_and(|canopy| *offset > canopy);
            if let Some(entity) = entity.filter(|_| under_canopy) {
                commands.entity(entity).insert(UnderCanopy);
            }
            if entity.is_none() {
                debug!(
                    "celestial: {} has no resolvable mesh {}",
                    String::from_utf8_lossy(name),
                    String::from_utf8_lossy(&def.mesh_id)
                );
            }
            entity
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn sync_celestial_particles(
    scene_state: Res<SceneState>,
    transition: Res<WeatherTransition>,
    mut store: ResMut<CelestialParticles>,
    mut dat_celestials: ResMut<DatCelestials>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<crate::ffxi_particle_material::FfxiParticleMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut sim: ResMut<ParticleSimulator>,
    mut commands: Commands,
    dats: Res<ZoneDats>,
    global: Option<Res<GlobalEffectDir>>,
) {
    let file_id = effective_zone_file_id(&scene_state.snapshot);
    // OnExit(InGame) does not fire on a zone warp, so the previous zone's sets are
    // despawned explicitly here.
    if store.file_id != Some(file_id) {
        let old: Vec<Entity> = store.entities().collect();
        for e in old {
            commands.entity(e).try_despawn();
        }
        store.sets.clear();
        store.resolved.clear();
        store.file_id = Some(file_id);
        store.job.cancel();
        // With a new zone to read, the hand-authored discs wait for its answer: they would
        // flash in every zone that ships its own sun and moon.
        if file_id.is_none() {
            dat_celestials.active = false;
        }
    }

    let live: Vec<WeatherTypeId> = transition.weights().map(|(weather, _)| weather).collect();
    let missing: Vec<WeatherTypeId> = live
        .iter()
        .copied()
        .filter(|weather| !store.resolved.contains_key(weather))
        .collect();

    let landed = match dats.poll(file_id) {
        Poll::Ready(Some(dat)) if !missing.is_empty() => {
            let source = Arc::clone(&dat);
            let weathers = missing.clone();
            let work = move || read_celestial_sets(&source, weathers);
            let key = (dat.file_id(), missing.clone());
            store
                .job
                .poll(&dats, "celestial_particles", key, work)
                .map(|sets| (Some(dat), sets))
        }
        Poll::Ready(None) if !missing.is_empty() => Some((
            None,
            missing.iter().map(|weather| (*weather, None)).collect(),
        )),
        _ => None,
    };
    let waiting = !missing.is_empty() && landed.is_none();
    if let Some((dat, sets)) = landed {
        let _work = MainThreadWork::start("celestial_particles", file_id);
        let scopes = dat.as_deref().map(|dat| ResourceScopes {
            local: dat.tree(),
            global: global.as_ref().and_then(|g| g.resource_tree.as_deref()),
        });
        for (weather, read) in sets {
            let Some(CelestialSetDefs {
                set,
                defs,
                last_canopy,
                assets,
            }) = read
            else {
                info!(
                    "celestial: DAT {file_id:?} weather {} ships no sun/moon generators",
                    String::from_utf8_lossy(&weather)
                );
                store.resolved.insert(weather, None);
                continue;
            };
            store.resolved.insert(weather, Some(set));
            if store.sets.contains_key(&set) {
                continue;
            }
            let entities = spawn_celestial_set(
                &assets,
                &defs,
                last_canopy,
                scopes.as_ref(),
                global.as_ref().map(|g| &g.assets),
                &mut meshes,
                &mut mats,
                &mut images,
                &mut sim,
                &mut commands,
            );
            info!(
                "celestial: DAT {file_id:?} weather {} → {}/{} generator(s)",
                String::from_utf8_lossy(&weather),
                entities.len(),
                defs.len(),
            );
            store.sets.insert(set, entities);
        }
    }

    // A weather leaves the transition once its weight reaches zero; its set goes with it.
    if store.resolved.keys().any(|weather| !live.contains(weather)) {
        store.resolved.retain(|weather, _| live.contains(weather));
        let kept: Vec<WeatherTypeId> = store.resolved.values().flatten().copied().collect();
        let dropped: Vec<WeatherTypeId> = store
            .sets
            .keys()
            .copied()
            .filter(|set| !kept.contains(set))
            .collect();
        for set in dropped {
            for e in store.sets.remove(&set).unwrap_or_default() {
                commands.entity(e).try_despawn();
            }
        }
    }

    if store.is_changed() && !waiting {
        dat_celestials.active = store.entities().next().is_some();
    }
}

// Each set's particle alpha follows its weather's share of the transition: the reference
// multiplies the incoming set's alpha by w and the outgoing set's by 1 - w.
fn weight_celestial_sets(
    transition: Res<WeatherTransition>,
    store: Res<CelestialParticles>,
    mut sim: ResMut<ParticleSimulator>,
) {
    let shares = store.set_shares(&transition);
    for (set, entities) in &store.sets {
        let weight = shares.get(set).map_or(0.0, |share| share.weight).min(1.0);
        for &entity in entities {
            sim.set_generator_alpha_scale(entity, weight);
        }
    }
}

// A Sun-attached generator sits at camera_eye + 1000 x S and a Moon-attached one at
// camera_eye - 900 x S, so the sky stays a fixed distance ahead however far the player walks
// (docs/sun-direction-observations-20261129.json, anchors).
fn track_celestial_bodies(
    sky: Res<VanaSky>,
    vana_clock: Res<kuluu_render_core::vana_time::VanaClock>,
    cam: Query<&GlobalTransform, With<kuluu_render_gfx::weather::ZoneViewCamera>>,
    mut sim: ResMut<ParticleSimulator>,
) {
    let day = vana_day_index(&vana_clock);
    sim.set_celestial_clock(CelestialClock {
        // research/xim EnvironmentManager getFullDayInterpolation: the fraction of the
        // Vana'diel day the ClockValueUpdater curves are sampled at.
        day_fraction: (sky.hour / 24.0).rem_euclid(1.0),
        day_of_week: (day % ffxi_dat::particle_gen::DAYS_OF_WEEK as u64) as usize,
        moon_phase: moon_phase_frame(sky.moon_phase),
        ..Default::default()
    });

    let Some(cam) = cam.iter().next() else {
        return;
    };
    let cam_pos = cam.translation();
    let sun_dir = sky.sun_direction;
    sim.set_celestial_origins(
        cam_pos + sun_dir * SUN_DISTANCE,
        cam_pos - sun_dir * MOON_DISTANCE,
    );
}

// The celestial set draws in the sky pass without fog, and its additive glows sum with the dome
// in gamma (FfxiParticleMaterial::set_sky_layer). Re-applied when the set respawns or the dome
// changes.
fn mark_celestial_sky_layers(
    store: Res<CelestialParticles>,
    backdrop: Option<Res<kuluu_render_gfx::skybox::SkyBackdrop>>,
    handles: Query<(
        &MeshMaterial3d<crate::ffxi_particle_material::FfxiParticleMaterial>,
        Has<UnderCanopy>,
    )>,
    mut mats: ResMut<Assets<crate::ffxi_particle_material::FfxiParticleMaterial>>,
) {
    let Some(backdrop) = backdrop else {
        return;
    };
    if !store.is_changed() && !backdrop.is_changed() {
        return;
    }
    for entity in store.entities() {
        let Ok((handle, under_canopy)) = handles.get(entity) else {
            continue;
        };
        if let Some(mut mat) = mats.get_mut(&handle.0) {
            if under_canopy {
                mat.set_sky_layer_under_canopy(&backdrop);
            } else {
                mat.set_sky_layer(&backdrop);
            }
        }
    }
}

/// Reads the zone's sun inputs when the zone DAT changes. A zone without `@ini` clock or tilt
/// stages resets them to the untilted live clock.
fn sync_zone_celestial(
    scene_state: Res<SceneState>,
    dats: Res<ZoneDats>,
    mut celestial: ResMut<ZoneCelestial>,
    mut loaded: Local<Option<Option<u32>>>,
) {
    let file_id = effective_zone_file_id(&scene_state.snapshot);
    if *loaded == Some(file_id) {
        return;
    }
    let Poll::Ready(dat) = dats.poll(file_id) else {
        return;
    };
    let _work = MainThreadWork::start("zone_celestial", file_id);
    *loaded = Some(file_id);
    let next = dat
        .map(|dat| ZoneCelestial::from_zone_dat(dat.bytes()))
        .unwrap_or_default();
    if celestial.set_if_neq(next) {
        info!("celestial: zone DAT {file_id:?} sun inputs {next:?}");
    }
}

pub struct CelestialParticlesPlugin;

impl Plugin for CelestialParticlesPlugin {
    fn build(&self, app: &mut App) {
        require_zone_dats(app);
        app.init_resource::<CelestialParticles>()
            .init_resource::<DatCelestials>()
            .init_resource::<ZoneCelestial>()
            .add_systems(
                Update,
                sync_zone_celestial
                    .after(ZoneDatSet)
                    .before(kuluu_render_gfx::sun_moon::sun_moon_system),
            )
            .add_systems(
                Update,
                (
                    sync_celestial_particles,
                    weight_celestial_sets,
                    mark_celestial_sky_layers,
                    track_celestial_bodies,
                )
                    .chain()
                    .after(ZoneDatSet)
                    .after(WeatherTransitionSet)
                    .after(kuluu_render_gfx::sun_moon::sun_moon_system)
                    // The simulator bakes each generator's colour into its mesh, so the
                    // celestial clock and camera-relative origins have to be in place before
                    // it runs. Unordered, frame 0 rebuilds with a Default clock — day
                    // fraction 0, where the moon's authored alpha curve is 0 — and the
                    // billboard bakes black.
                    .before(crate::particle_sim::sync_particle_meshes),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hand-authored discs stay off until the late DAT says that it ships no set, and a
    /// weather change under the same DAT is read too.
    #[test]
    fn a_late_dat_and_a_later_weather_both_resolve() {
        use kuluu_render_gfx::zone_dat::{app_awaiting_a_dat, land_empty_dat};
        let mut transition = WeatherTransition::default();
        transition.snap(*b"fine");
        let mut app = app_awaiting_a_dat();
        app.insert_resource(transition)
            .insert_resource(DatCelestials { active: true })
            .init_resource::<CelestialParticles>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<crate::ffxi_particle_material::FfxiParticleMaterial>>()
            .init_resource::<ParticleSimulator>()
            .add_systems(Update, sync_celestial_particles.after(ZoneDatSet));
        app.update();
        assert!(app.world().resource::<DatCelestials>().active);
        land_empty_dat(&mut app);
        assert!(!app.world().resource::<DatCelestials>().active);
        app.world_mut()
            .resource_mut::<WeatherTransition>()
            .snap(*b"rain");
        app.update();
        kuluu_render_gfx::zone_dat::update_until_settled(&mut app);
        let store = app.world().resource::<CelestialParticles>();
        assert_eq!(store.resolved.get(b"rain"), Some(&None));
    }

    /// The census labels a sun or moon generator by its chunk id, not four NUL bytes.
    #[test]
    fn celestial_generators_carry_their_chunk_id_for_the_census() {
        assert_eq!(celestial_generator_options(*b"sun1").name, Some(*b"sun1"));
    }

    // Retail-byte guard (skips without an install): zoning into Reisenjima sets its tilt, and
    // the next zone without `@ini` sun stages resets it.
    #[test]
    fn real_dat_zone_change_sets_and_resets_the_sun_inputs() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<ZoneCelestial>()
            .insert_resource(kuluu_render_core::dat_root::SharedDatRoot(Some(
                std::sync::Arc::new(root),
            )))
            .add_systems(Update, sync_zone_celestial.after(ZoneDatSet));
        require_zone_dats(&mut app);
        let enter = |app: &mut App, zone: u16| {
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .zone_id = Some(zone);
            kuluu_render_gfx::zone_dat::update_until_settled(app);
            *app.world().resource::<ZoneCelestial>()
        };
        assert_eq!(enter(&mut app, 291).tilt_deg, 36.0);
        assert_eq!(enter(&mut app, 248), ZoneCelestial::default());
        assert_eq!(enter(&mut app, 293).clock_override_hour, Some(14.0));
    }

    // Selbina authors `ksr1`/`ksg1`/`ksb1` under both weat/fine and weat/mist. The file-wide
    // asset map keeps mist's copy, which lit the fine glow dome with mist's warmer, brighter
    // ramp.
    #[test]
    fn real_dat_celestial_tracks_resolve_in_their_weather_subtree() {
        const SELBINA: u16 = 248;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(bytes) = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(SELBINA), None)
            .and_then(|id| root.resolve(id).ok())
            .and_then(|loc| std::fs::read(loc.path_under(&root)).ok())
        else {
            return;
        };
        let tree = ffxi_dat::chunk::walk_tree(&bytes);
        let Some(set) = find_weat_set(&tree, *b"fine").filter(|s| s.dir.chunk.name == *b"fine")
        else {
            return;
        };
        let fine = set.dir;
        let authored = |name: [u8; 4]| {
            fine.children
                .iter()
                .find(|c| c.chunk.name == name && c.chunk.kind == ChunkKind::KeyFrame as u8)
                .map(|c| ffxi_dat::particle_gen::KeyFrameTrack::parse(c.chunk.data))
        };
        let scoped = celestial_assets(set, &bytes);
        let (_s, whole, _c) = crate::scheduler_runtime::parse_action_bytes(&bytes);
        let mut shadowed = false;
        for name in [*b"ksr1", *b"ksg1", *b"ksb1"] {
            let Some(track) = authored(name) else {
                continue;
            };
            assert_eq!(scoped.keyframes.get(&name), Some(&track));
            shadowed |= whole.keyframes.get(&name) != Some(&track);
        }
        assert!(
            shadowed,
            "the file-wide map no longer shadows fine's tracks; this guard proves nothing"
        );
        assert!(!collect_celestial_defs(fine).is_empty());
    }

    // The glow dome mesh a weather's sun generator binds, as decoded vertex positions.
    fn bound_sun_positions(bytes: &[u8], weather: [u8; 4], generator: [u8; 4]) -> Vec<[f32; 3]> {
        let tree = ffxi_dat::chunk::walk_tree(bytes);
        let set = find_weat_set(&tree, weather)
            .filter(|s| s.dir.chunk.name == weather)
            .expect("the zone ships this weather");
        let (_, def, offset) = collect_celestial_defs_at(set.dir)
            .into_iter()
            .find(|(name, ..)| *name == generator)
            .expect("the weather ships this sun generator");
        let resources = kuluu_render_gfx::mesh_link::DatResourceTree::new(bytes.to_vec());
        let scopes = ResourceScopes {
            local: &resources,
            global: None,
        };
        let assets = celestial_assets(set, bytes);
        match link_zone_mesh_at(&scopes, offset, &def, &assets, None) {
            kuluu_render_gfx::mesh_link::ZoneMeshLookup::Linked(link) => match link.mesh {
                kuluu_render_gfx::mesh_link::LinkedMesh::Mmb(mesh) => mesh.positions,
                other => panic!("sun glow bound a non-MMB mesh: {other:?}"),
            },
            other => panic!("sun glow did not bind: {}", other.describe()),
        }
    }

    // The positions of the MMB `weat/<weather>/<name>`.
    fn weat_mmb_positions(bytes: &[u8], weather: [u8; 4], name: [u8; 4]) -> Vec<[f32; 3]> {
        let tree = ffxi_dat::chunk::walk_tree(bytes);
        let set = find_weat_set(&tree, weather).expect("the zone ships this weather");
        let dir = set
            .weat
            .children
            .iter()
            .find(|c| c.chunk.name == weather)
            .expect("the weat container holds the weather");
        let chunk = dir
            .children
            .iter()
            .find(|c| c.chunk.name == name && c.chunk.kind == ChunkKind::Mmb as u8)
            .expect("the weather holds the MMB");
        kuluu_render_gfx::action_assets::mmb_sprite_mesh(chunk.chunk.data)
            .expect("the MMB decodes")
            .positions
    }

    fn zone_dat(root: &ffxi_dat::DatRoot, zone: u16) -> Option<Vec<u8>> {
        ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(zone), None)
            .and_then(|id| root.resolve(id).ok())
            .and_then(|loc| std::fs::read(loc.path_under(root)).ok())
    }

    // Selbina's `fine` lists its moon set after `cld1` and `cld2`, and the reference draws the
    // moon disc and halo before both sheets (docs/moon-disc-paired-implement-084c-w1-20261223.json).
    #[test]
    fn real_dat_fine_moon_draws_under_the_canopy() {
        const SELBINA: u16 = 248;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(bytes) = zone_dat(&root, SELBINA) else {
            return;
        };
        let tree = ffxi_dat::chunk::walk_tree(&bytes);
        let set = find_weat_set(&tree, *b"fine").expect("Selbina ships this weather");
        let canopy = last_canopy_offset(set.dir).expect("the weather ships a canopy");
        let moon: Vec<usize> = collect_celestial_defs_at(set.dir)
            .into_iter()
            .filter(|(_, def, _)| def.attach_type == AttachType::Moon)
            .map(|(.., offset)| offset)
            .collect();
        assert!(!moon.is_empty());
        assert!(moon.iter().all(|offset| *offset > canopy));
    }

    // Selbina's `clod` lists `sun1` after `cld1` and `cld2`; its `suny` lists `sun0` first.
    #[test]
    fn real_dat_sun_order_against_the_canopy_follows_the_chunk_order() {
        const SELBINA: u16 = 248;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(bytes) = zone_dat(&root, SELBINA) else {
            return;
        };
        let tree = ffxi_dat::chunk::walk_tree(&bytes);
        for (weather, sun, under) in [(*b"clod", *b"sun1", true), (*b"suny", *b"sun0", false)] {
            let set = find_weat_set(&tree, weather).expect("Selbina ships this weather");
            let (.., offset) = collect_celestial_defs_at(set.dir)
                .into_iter()
                .find(|(name, ..)| *name == sun)
                .expect("the weather ships this sun generator");
            let canopy = last_canopy_offset(set.dir).expect("the weather ships a canopy");
            assert_eq!(offset > canopy, under);
        }
    }

    // Every weather's `suns` and `sun2` is MMB model `sunsphere`, and a sun glow draws the
    // first `sunsphere` in the zone DAT. Reference drawlog boxes (kuluu-next-fk50.146): Attohwa
    // Chasm's fine `sun1` and dust `sun0` draw `clod/sun2` (x 0..11.35), not `fine/suns` or
    // `dust/suns` (x 0..16.35). Selbina's fine `sun1` draws `suny/suns` (x 0..16.35).
    #[test]
    fn real_dat_sun_glow_binds_the_first_mmb_with_its_model_name() {
        const SELBINA: u16 = 248;
        const ATTOHWA_CHASM: u16 = 7;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        if let Some(bytes) = zone_dat(&root, SELBINA) {
            let bound = bound_sun_positions(&bytes, *b"fine", *b"sun1");
            assert_eq!(bound, weat_mmb_positions(&bytes, *b"suny", *b"suns"));
            assert_ne!(bound, weat_mmb_positions(&bytes, *b"fine", *b"suns"));
        }
        if let Some(bytes) = zone_dat(&root, ATTOHWA_CHASM) {
            let clod = weat_mmb_positions(&bytes, *b"clod", *b"sun2");
            assert_eq!(bound_sun_positions(&bytes, *b"fine", *b"sun1"), clod);
            assert_eq!(bound_sun_positions(&bytes, *b"dust", *b"sun0"), clod);
            assert_ne!(clod, weat_mmb_positions(&bytes, *b"dust", *b"suns"));
        }
    }

    // Reisenjima ships no `sun1` under `suny`; its sunshine sky draws the `sun0` glow. The
    // reference keeps drawing it under weather 1 (kuluu-next-fk50.160, tf alpha 0x73 = sun0's
    // 0.451), so the sunshine set must resolve and bind.
    #[test]
    fn real_dat_reisenjima_sunshine_keeps_its_sun_glow() {
        const REISENJIMA: u16 = 291;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(bytes) = zone_dat(&root, REISENJIMA) else {
            return;
        };
        let tree = ffxi_dat::chunk::walk_tree(&bytes);
        let set = find_weat_set(&tree, *b"suny").expect("the zone ships suny");
        let names: Vec<[u8; 4]> = collect_celestial_defs(set.dir)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert!(names.contains(b"sun0"), "suny generators: {names:?}");
        assert!(!names.contains(b"sun1"), "suny generators: {names:?}");
    }

    // research/xim EnvironmentManager.kt getMoonPosition — the moon rides the sun's circle offset by
    // pi. track_celestial_bodies derives the moon origin as the sun direction negated, which
    // only equals retail's `Vector3f(sin(a+pi), cos(a+pi), 0)` while the sun arc itself stays
    // in the XY plane (no z tilt) and unit-length.
    #[test]
    fn negating_the_sun_matches_retails_moon_arc() {
        for hour in 0..24 {
            let hour = hour as f32;
            let a = (hour / 24.0) * std::f32::consts::TAU;
            let moon_ffxi = Vec3::new(
                (a + std::f32::consts::PI).sin(),
                (a + std::f32::consts::PI).cos(),
                0.0,
            );
            // FFXI -> Bevy for a direction: (x, -y, -z), same mapping as scene::mzb_to_bevy.
            let expected = Vec3::new(moon_ffxi.x, -moon_ffxi.y, -moon_ffxi.z);
            let derived = -kuluu_render_gfx::sun_moon::sun_direction(hour);
            assert!(
                derived.distance(expected) < 1e-5,
                "hour {hour}: derived {derived:?} != retail {expected:?}"
            );
        }
    }

    /// The two links this test drives through the production entry point: the
    /// celestial set asks for the undither, and `spawn_zone_particle_generator`
    /// carries that request through mesh resolution into the sheet it binds on
    /// the material. A synthetic nibble 7/8 sheet - the pattern
    /// `weat/<type>/kasa` ships end to end - makes a celestial spawn
    /// distinguishable from every other generator set by alpha alone.
    #[test]
    fn the_celestial_spawn_binds_an_undithered_sheet() {
        use crate::ffxi_particle_material::FfxiParticleMaterial;
        use crate::particle_sim::spawn_zone_particle_generator;
        use ffxi_dat::d3m::{D3m, D3mVertex};
        use ffxi_dat::particle_gen::ParticleMeshKind;
        use ffxi_dat::texture::{DecodedTexture, TexFormat};

        const MESH_ID: [u8; 4] = *b"kasa";
        const TEXTURE_NAME: &[u8; 16] = b"moon    kasa    ";
        const DITHER_LO: u8 = 0x77;
        const DITHER_HI: u8 = 0x88;
        const SIDE: u32 = 8;
        /// 0x80's recovered mean is 127.5, which no 8-bit alpha holds, so it splits 127/128.
        /// One step is the floor, not a slack tolerance.
        const RESOLVED_RESIDUAL_MAX: u8 = 1;

        let mut rgba = Vec::with_capacity((SIDE * SIDE * 4) as usize);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let a = if (x + y) % 2 == 0 {
                    DITHER_LO
                } else {
                    DITHER_HI
                };
                rgba.extend_from_slice(&[40, 50, 60, a]);
            }
        }

        let mut assets = ActionAssets::default();
        assets.d3ms.insert(
            MESH_ID,
            D3m {
                name: MESH_ID,
                num_triangles: 1,
                material_count: 1,
                texture_name: *TEXTURE_NAME,
                vertices: vec![
                    D3mVertex {
                        pos: [0.0; 3],
                        normal: [0.0, 1.0, 0.0],
                        color: [1.0; 4],
                        uv: [0.0, 0.0],
                    };
                    3
                ],
            },
        );
        assets.texture_links.flat.insert(
            (ffxi_dat::ChunkKind::D3m as u8, MESH_ID),
            kuluu_render_gfx::action_assets::TextureLink {
                name: *TEXTURE_NAME,
                tier1: Some(std::sync::Arc::new(DecodedTexture {
                    width: SIDE,
                    height: SIDE,
                    format_tag: TexFormat::Dxt3,
                    alpha_scale: ffxi_dat::texture::AlphaScale::Stored,
                    rgba,
                })),
                zone_local_half: None,
            },
        );

        let def = ParticleGeneratorDef {
            mesh_id: MESH_ID,
            mesh_kind: ParticleMeshKind::StaticMesh,
            ..Default::default()
        };

        let bound_alpha =
            |mats: &Assets<FfxiParticleMaterial>, images: &Assets<Image>| -> Vec<u8> {
                let handle = mats
                    .iter()
                    .next()
                    .expect("the spawn adds one material")
                    .1
                    .texture
                    .clone()
                    .expect("the material binds the sheet");
                images
                    .get(&handle)
                    .and_then(|i| i.data.clone())
                    .expect("the bound texture carries its texels")
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| p[3])
                    .collect()
            };

        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let mut mats = Assets::<FfxiParticleMaterial>::default();
        let mut images = Assets::<Image>::default();
        let mut sim = ParticleSimulator::default();
        let spawned = {
            let mut commands = world.commands();
            spawn_celestial_set(
                &assets,
                &[(MESH_ID, def, 0)],
                None,
                None,
                None,
                &mut meshes,
                &mut mats,
                &mut images,
                &mut sim,
                &mut commands,
            )
        };
        assert_eq!(spawned.len(), 1, "the synthetic celestial mesh resolves");
        let celestial = bound_alpha(&mats, &images);
        let min = *celestial.iter().min().expect("non-empty");
        let max = *celestial.iter().max().expect("non-empty");
        assert!(
            max - min <= RESOLVED_RESIDUAL_MAX && min > DITHER_LO,
            "the celestial spawn bound a still-dithered sheet: alpha {min}..{max}"
        );

        let mut plain_mats = Assets::<FfxiParticleMaterial>::default();
        let mut plain_images = Assets::<Image>::default();
        {
            let mut commands = world.commands();
            spawn_zone_particle_generator(
                def,
                &assets,
                None,
                Vec3::ZERO,
                ZoneGeneratorOptions::default(),
                &mut meshes,
                &mut plain_mats,
                &mut plain_images,
                &mut sim,
                &mut commands,
            )
            .expect("the synthetic mesh resolves for a plain generator too");
        }
        let plain = bound_alpha(&plain_mats, &plain_images);
        assert!(
            plain.contains(&DITHER_LO) && plain.contains(&DITHER_HI),
            "every other generator set must keep the stipple"
        );
    }

    // The sun/moon sets fade like the canopy: the incoming set by w, the outgoing by
    // 1 - w. A weather without celestial generators adds no weight to any set.
    #[test]
    fn celestial_set_weights_follow_the_transition() {
        const FADE_SECS: f32 = 60.0;
        const HALF: f32 = FADE_SECS / 2.0;
        let (fine, rain) = (*b"fine", *b"rain");
        let mut transition = WeatherTransition::default();
        transition.snap(fine);
        transition.begin(rain, 0.0, FADE_SECS);
        transition.advance(HALF);

        let mut store = CelestialParticles::default();
        store.resolved.insert(fine, Some(fine));
        store.resolved.insert(rain, None);
        let shares = store.set_shares(&transition);
        assert_eq!(shares.len(), 1);
        assert!((shares[&fine].weight - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_shared_celestial_set_takes_the_newest_weathers_weight() {
        const FADE_SECS: f32 = 60.0;
        let (suny, rain) = (*b"suny", *b"rain");
        let mut transition = WeatherTransition::default();
        transition.snap(suny);
        transition.begin(rain, 0.0, FADE_SECS);
        transition.advance(FADE_SECS / 4.0);

        let mut store = CelestialParticles::default();
        store.resolved.insert(suny, Some(suny));
        store.resolved.insert(rain, Some(suny));
        assert!((store.set_shares(&transition)[&suny].weight - 0.25).abs() < 1e-6);
    }
}
