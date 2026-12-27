//! The draw order of Valkurm Dunes' surf sheets
//! (docs/valkurm-routine-sheet-order-implement-084c-w735-20261226.json).

use super::*;
use crate::ffxi_particle_material::constant_sort_distances;
use kuluu_render_gfx::skybox::SKY_SORT_DEPTH_UNDER_CANOPY;

/// The Valkurm Dunes model, ROM/0/102.DAT.
const VALKURM_FILE: u32 = 203;
const SURF_DIR: [u8; 4] = *b"umi3";
/// The wave sheets that one pass of the surf routine starts, in start order.
const WAVE_SHEETS: [[u8; 4]; 4] = [*b"uma3", *b"umk3", *b"uma2", *b"umk2"];
/// The sheets that run from zone load, in file order.
const LASTING_SHEETS: [[u8; 4]; 6] = [*b"umc1", *b"uma1", *b"umf1", *b"umf2", *b"umc2", *b"ukro"];
/// How far the sun, the lowest sky layer, can move a sky sort distance.
const SKY_LAYER_REACH: f32 = 1000.0;

fn valkurm_assets() -> Option<ActionAssets> {
    let root = ffxi_dat::archive::open_test_install()?;
    let path = root.resolve(VALKURM_FILE).ok()?.path_under(&root);
    let bytes = std::fs::read(path).ok()?;
    Some(crate::scheduler_runtime::parse_action_bytes(&bytes).1)
}

/// The constant keys of the wave sheets as a routine on `owner` starts them.
fn started_wave_keys(assets: ActionAssets, zone_owner: bool) -> Vec<([u8; 4], (f32, usize))> {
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
    for name in WAVE_SHEETS {
        let mut stage = particle_stage(name);
        stage.stage.local_dir = SURF_DIR;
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
    assert_eq!(generators.len(), WAVE_SHEETS.len());
    let materials = world.resource::<Assets<FfxiParticleMaterial>>();
    WAVE_SHEETS
        .into_iter()
        .zip(generators)
        .map(|(name, generator)| {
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

/// The reference draws the newest wave sheet first, all of them before the cloud canopy, and the
/// teal `uma1` sheet over them. Drawn last, the grey `umk2` hid the teal shallows once a wave.
#[test]
fn real_dat_valkurm_wave_sheets_draw_newest_first_under_the_lasting_sea() {
    let Some(assets) = valkurm_assets() else {
        return;
    };
    let mut keyed: Vec<_> = LASTING_SHEETS
        .into_iter()
        .map(|name| {
            let def = assets.particle_defs_by_dir[&(SURF_DIR, name)];
            let file_order = def.chunk_rank as usize + 1;
            let material = FfxiParticleMaterial::for_def(&def, None, file_order, D3mDrawPath::Mmb);
            (name, material.constant_key().unwrap())
        })
        .collect();
    keyed.extend(started_wave_keys(assets, true));
    let mut drawn = constant_sort_distances(keyed);
    drawn.sort_by(|a, b| a.1.total_cmp(&b.1));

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

/// An actor's effect keeps its plain key, which draws over the sky.
#[test]
fn real_dat_a_routine_off_the_zone_keeps_the_plain_key() {
    let Some(assets) = valkurm_assets() else {
        return;
    };
    for (_, (key, order)) in started_wave_keys(assets, false) {
        assert!(key < kuluu_render_core::element_sort::UNDER_SKY_KEY);
        assert_eq!(order, NO_DAT_ORDER);
    }
}
