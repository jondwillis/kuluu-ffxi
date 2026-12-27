//! The draw order of the surf sheets of Valkurm Dunes
//! (docs/valkurm-routine-sheet-order-implement-084c-w735-20261226.json) and Yahse Hunting Grounds
//! (docs/routine-sheet-order-reach-implement-084c-w735-20261226.json).

use super::*;
use crate::ffxi_particle_material::constant_distances;
use kuluu_render_gfx::skybox::SKY_SORT_DEPTH_UNDER_CANOPY;

/// The Valkurm Dunes model, ROM/0/102.DAT.
const VALKURM_FILE: u32 = 203;
const SURF_DIR: [u8; 4] = *b"umi3";
/// The Yahse Hunting Grounds model, ROM9/0/7.DAT.
const YAHSE_FILE: u32 = 83895;
const YAHSE_DIR: [u8; 4] = *b"umi1";
/// The wave sheets that one pass of the surf routine starts, in start order.
const WAVE_SHEETS: [[u8; 4]; 4] = [*b"uma3", *b"umk3", *b"uma2", *b"umk2"];
/// The sheets that run from zone load, in file order.
const LASTING_SHEETS: [[u8; 4]; 6] = [*b"umc1", *b"uma1", *b"umf1", *b"umf2", *b"umc2", *b"ukro"];
/// How far the sun, the lowest sky layer, can move a sky sort distance.
const SKY_LAYER_REACH: f32 = 1000.0;

fn zone_assets(file: u32) -> Option<ActionAssets> {
    let root = ffxi_dat::archive::open_test_install()?;
    let path = root.resolve(file).ok()?.path_under(&root);
    let bytes = std::fs::read(path).ok()?;
    Some(crate::scheduler_runtime::parse_action_bytes(&bytes).1)
}

/// The constant keys of `sheets` as one routine starts them in turn.
fn started_keys(
    assets: ActionAssets,
    dir: [u8; 4],
    sheets: &[[u8; 4]],
    zone_owner: bool,
) -> Vec<([u8; 4], f32)> {
    let mut app = App::new();
    app.add_plugins(bevy::asset::AssetPlugin::default())
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<FfxiParticleMaterial>()
        .init_resource::<ParticleSimulator>()
        .init_resource::<kuluu_render_gfx::distortion_pass::ActiveDistortion>()
        .add_message::<SchedulerStageEvent>()
        .add_message::<crate::scheduler_runtime::ParticleSpawnTrace>()
        .add_message::<crate::audio::SfxEvent>()
        .add_systems(Update, spawn_particle_generators);
    let actor = app.world_mut().spawn((assets, Transform::IDENTITY)).id();
    if zone_owner {
        app.world_mut().entity_mut(actor).insert(ZoneRoutineOwner);
    }
    for &name in sheets {
        let mut stage = particle_stage(name);
        stage.stage.local_dir = dir;
        app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor,
            target: None,
            stage,
            scheduler: *b"umi1",
        });
        app.update();
    }
    let world = app.world();
    let generators = &world.resource::<ParticleSimulator>().generators;
    assert_eq!(generators.len(), sheets.len());
    let materials = world.resource::<Assets<FfxiParticleMaterial>>();
    sheets
        .iter()
        .zip(generators)
        .map(|(&name, generator)| {
            let handle = world
                .get::<MeshMaterial3d<FfxiParticleMaterial>>(generator.entity)
                .unwrap();
            (
                name,
                materials.get(&handle.0).unwrap().constant_key().unwrap(),
            )
        })
        .collect()
}

/// The constant keys of the zone's own `sheets`.
fn zone_keys(assets: &ActionAssets, dir: [u8; 4], sheets: &[[u8; 4]]) -> Vec<([u8; 4], f32)> {
    sheets
        .iter()
        .map(|&name| {
            let def = assets.particle_defs_by_dir[&(dir, name)];
            let file_order = def.chunk_rank as usize + 1;
            let material = FfxiParticleMaterial::for_def(&def, None, file_order, D3mDrawPath::Mmb);
            (name, material.constant_key().unwrap())
        })
        .collect()
}

/// The sheets in the order they draw. `keyed` lists them oldest first.
fn draw_order(keyed: Vec<([u8; 4], f32)>) -> Vec<([u8; 4], f32)> {
    let births: Vec<_> = keyed
        .into_iter()
        .zip(0u64..)
        .map(|((name, key), birth)| (name, key, birth))
        .collect();
    let mut drawn: Vec<_> = constant_distances(&births).collect();
    drawn.sort_by(|a, b| a.1.total_cmp(&b.1));
    drawn
}

/// The reference draws the newest wave sheet first, all of them before the cloud canopy, and the
/// teal `uma1` sheet over them. Drawn last, the grey `umk2` hid the teal shallows once a wave.
#[test]
fn real_dat_valkurm_wave_sheets_draw_newest_first_under_the_lasting_sea() {
    let Some(assets) = zone_assets(VALKURM_FILE) else {
        return;
    };
    let mut keyed = zone_keys(&assets, SURF_DIR, &LASTING_SHEETS);
    keyed.extend(started_keys(assets, SURF_DIR, &WAVE_SHEETS, true));
    let drawn = draw_order(keyed);

    for (name, distance) in &drawn[..WAVE_SHEETS.len()] {
        assert!(
            *distance < SKY_SORT_DEPTH_UNDER_CANOPY - SKY_LAYER_REACH,
            "{}",
            String::from_utf8_lossy(name)
        );
    }
    let order: Vec<_> = drawn.into_iter().map(|(name, _)| name).collect();
    let expected: Vec<_> = WAVE_SHEETS
        .into_iter()
        .rev()
        .chain(LASTING_SHEETS.into_iter().rev())
        .collect();
    assert_eq!(order, expected);
}

/// The reference draws the newest `1enq` crest before the routine's older sheets, and the
/// lasting `1kwg` after them.
#[test]
fn real_dat_yahse_crest_draws_before_the_routine_sheets() {
    let Some(assets) = zone_assets(YAHSE_FILE) else {
        return;
    };
    let mut keyed = zone_keys(&assets, YAHSE_DIR, &[*b"1kwg"]);
    let newest = zone_keys(&assets, YAHSE_DIR, &[*b"1enq"]);
    keyed.extend(started_keys(assets, YAHSE_DIR, &[*b"1dke", *b"1dkf"], true));
    keyed.extend(newest);
    let order: Vec<_> = draw_order(keyed)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(order, [*b"1enq", *b"1dkf", *b"1dke", *b"1kwg"]);
}

/// An actor's effect keeps its plain key, which draws over the sky.
#[test]
fn real_dat_a_routine_off_the_zone_keeps_the_plain_key() {
    let Some(assets) = zone_assets(VALKURM_FILE) else {
        return;
    };
    for (_, key) in started_keys(assets, SURF_DIR, &WAVE_SHEETS, false) {
        assert!(key < kuluu_render_core::element_sort::UNDER_SKY_KEY);
    }
}
