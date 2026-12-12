//! Walk of Echoes (zone 182) seed placement over the tile seam at x -200
//! (docs/walk-of-echoes-seam-trial-implement-0013-w25-20261212.json). The reference
//! lands off-seam seeds on the platform at wire z 56 and holds on the seam, where the
//! contact faces of the two tiles both miss. Skips without a retail DAT install.

use kuluu_render::dat_mzb::{
    build_collision_geometry, load_mzb_placed, MzbCollisionGeometry, SeedResolution,
};

const ZONE: u16 = 182;
const WIRE_Y: f32 = 227.0;

fn collision() -> Option<MzbCollisionGeometry> {
    let root = ffxi_dat::archive::open_test_install()?;
    bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
    let file_id = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(ZONE), None)?;
    let (submeshes, instances) = load_mzb_placed(&root, file_id, None).ok()?;
    Some(MzbCollisionGeometry::from_block(build_collision_geometry(
        &submeshes,
        &instances,
        Some(file_id),
    )))
}

#[test]
fn off_seam_seeds_land_on_the_platform() {
    let Some(geom) = collision() else {
        return;
    };
    for seed in [20.0f32, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0] {
        let resolution = geom.ground_seed_resolution(-199.9, WIRE_Y, seed);
        let SeedResolution::Floor(z) = resolution else {
            panic!("seed {seed} off the seam must land, got {resolution:?}");
        };
        assert!((z - 56.0).abs() < 0.05, "seed {seed} landed at {z}");
    }
}

#[test]
fn on_seam_seeds_hold() {
    let Some(geom) = collision() else {
        return;
    };
    for seed in [40.0f32, 50.0] {
        assert_eq!(
            geom.ground_seed_resolution(-200.0, WIRE_Y, seed),
            SeedResolution::Floorless,
            "seed {seed} on the seam must hold"
        );
    }
}
