//! Paired GM placements whose floor lies within the seed reach. The floorless hold
//! must not catch them. Reference heights are wire z, recorded on pin 4cb22de
//! (kuluu-next-fk50.3). Each test skips without a retail DAT install.

use kuluu_render::dat_mzb::{
    build_collision_geometry, load_mzb_placed, MzbCollisionGeometry, SeedResolution,
};

fn collision(zone: u16) -> Option<MzbCollisionGeometry> {
    let root = ffxi_dat::archive::open_test_install()?;
    bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
    let file_id = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(zone), None)?;
    let (submeshes, instances) = load_mzb_placed(&root, file_id, None).ok()?;
    Some(MzbCollisionGeometry::from_block(build_collision_geometry(
        &submeshes,
        &instances,
        Some(file_id),
    )))
}

/// Seeds `[x, y, z]` in wire order, so `!pos x z y zone` on the GM command line.
fn assert_lands_near(zone: u16, seed: [f32; 3], reference_z: f32) {
    assert_lands_within(zone, seed, reference_z, 0.5);
}

fn assert_lands_within(zone: u16, seed: [f32; 3], reference_z: f32, tolerance: f32) {
    let Some(geom) = collision(zone) else {
        return;
    };
    let [x, y, z] = seed;
    let resolution = geom.ground_seed_resolution(x, y, z);
    eprintln!("zone {zone} seed {seed:?}: {resolution:?}");
    let SeedResolution::Floor(landed) = resolution else {
        panic!("zone {zone} seed {seed:?} must land on a floor, got {resolution:?}");
    };
    assert!(
        (landed - reference_z).abs() < tolerance,
        "zone {zone} seed {seed:?} landed at wire z {landed}, reference {reference_z}"
    );
}

/// La Theine Plateau, `!pos -260 7.5 340 102`. The reference stands on the slope
/// at wire z 3.62, about 3.9 yalms under the seed.
#[test]
fn la_theine_slope_seed_lands_on_the_slope() {
    assert_lands_near(102, [-260.0, 340.0, 7.5], 3.621);
}

/// Mhaura, `!pos -27.2 -15.9 50.9 249`. The reference stands on the path at wire
/// z -15.77, not on the surface at wire z -8 in the same column.
#[test]
fn mhaura_path_seed_lands_on_the_path() {
    assert_lands_near(249, [-27.2, 50.9, -15.9], -15.774);
}

/// Seed at true height `seed_height` (`!pos x -seed_height y zone`, since the
/// command argument is wire z and positive wire z is below). Lands at true height
/// `landed_height`.
fn assert_height_lands(zone: u16, x: f32, y: f32, seed_height: f32, landed_height: f32) {
    assert_lands_within(zone, [x, y, -seed_height], -landed_height, 0.01);
}

/// Bastok Mines (234), kuluu-next-0cy.17: a sloped deferred floor tops at 4.024
/// over a non-deferred floor at 3.0. The reference lands seeds near the top on it.
#[test]
fn bastok_mines_seeds_land_on_the_deferred_top_within_reach() {
    for seed in [4.3, 4.0153, 3.8] {
        assert_height_lands(234, -9.8, -31.2, seed, 4.024);
    }
    for seed in [3.5, 3.2, 3.0] {
        assert_height_lands(234, -9.8, -31.2, seed, 3.0);
    }
}

/// Northern San d'Oria (231): a platform at 2.0 over the floor at 0.0.
#[test]
fn north_san_doria_platform_seeds_follow_the_nearest_floor_below() {
    for seed in [2.3, 2.0, 1.8, 1.5] {
        assert_height_lands(231, 31.8, 6.4, seed, 2.0);
    }
    for seed in [1.0, 0.5] {
        assert_height_lands(231, 31.8, 6.4, seed, 0.0);
    }
}

/// Columns whose deferred top lies above a non-deferred floor 2 to 39 yalms
/// lower. A seed 0.3 above the top lands on the top.
#[test]
fn seeds_above_deferred_floors_land_on_them() {
    let columns: [(u16, f32, f32, f32); 9] = [
        (231, -41.5, 36.5, 2.0),
        (234, -83.5, -14.5, -0.464),
        (230, -198.5, 37.5, 8.8),
        (231, -172.5, 161.5, -4.0),
        (230, -181.5, 44.5, 17.6),
        (230, 91.5, 74.5, 13.6),
        (231, -175.5, 149.5, -1.0),
        (231, -59.5, 76.5, 21.5),
        (231, -139.5, 114.5, 19.199),
    ];
    for (zone, x, y, top) in columns {
        assert_height_lands(zone, x, y, top + 0.3, top);
    }
}
