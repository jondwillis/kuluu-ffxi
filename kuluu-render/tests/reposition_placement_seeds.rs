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
        (landed - reference_z).abs() < 0.5,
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

/// Landing held to the recorded reference height, tighter than `assert_lands_near`.
fn assert_lands_exactly(zone: u16, x: f32, y: f32, height: f32, floor_height: f32) {
    let Some(geom) = collision(zone) else {
        return;
    };
    let resolution = geom.ground_seed_resolution(x, y, -height);
    let SeedResolution::Floor(landed) = resolution else {
        panic!("zone {zone} seed height {height} must land on a floor, got {resolution:?}");
    };
    assert!(
        (landed + floor_height).abs() < 0.01,
        "zone {zone} seed height {height} landed at wire z {landed}, reference height {floor_height}"
    );
}

/// Bastok Mines, `!pos -9.8 H -31.2 234`. A deferred sloped wall top at height
/// 4.024 shadows the floor at 3.0. The reference read height 3.0 for every seed.
#[test]
fn bastok_mines_seeds_skip_the_deferred_wall_top() {
    for height in [4.30, 4.0153, 3.5, 3.0] {
        assert_lands_exactly(234, -9.8, -31.2, height, 3.0);
    }
}

/// Northern San d'Oria, `!pos 31.8 H 6.4 231`. A deferred platform at height
/// 1.9998 shadows the floor at 0.0. The reference read height 0.0 for every seed.
#[test]
fn north_san_doria_seeds_skip_the_deferred_platform() {
    for height in [2.30, 2.0, 1.0] {
        assert_lands_exactly(231, 31.8, 6.4, height, 0.0);
    }
}
