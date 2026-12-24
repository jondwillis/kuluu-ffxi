use kuluu_render::dat_mzb::{
    build_collision_geometry, load_mzb_placed, MzbCollisionGeometry, SeedResolution,
};

/// Yahse Hunting Grounds (zone 260) after `!pos -449 -45 363 260`. The reference player ends
/// on the floor at wire z -1.234, about 43.8 yalms under the placed height
/// (docs/yahse-cloud-survey-131d-w115-20261205.json). Skips without a retail DAT install.
const ZONE: u16 = 260;
const SEED: [f32; 3] = [-449.0, 363.0, -45.0];
const REFERENCE_FLOOR_Z: f32 = -1.234;
const FLOOR_TOLERANCE: f32 = 0.5;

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
fn yahse_airborne_seed_lands_on_the_floor() {
    let Some(geom) = collision() else {
        return;
    };
    let [x, y, z] = SEED;
    for (h, n) in geom.ground_raycast_all(bevy::math::Vec2::new(x, -y)) {
        eprintln!("column hit bevy y {h} normal {n:?}");
    }
    let resolution = geom.ground_seed_resolution(x, y, z);
    let SeedResolution::Floor(floor_z) = resolution else {
        panic!("the airborne seed must land, got {resolution:?}");
    };
    assert!(
        (floor_z - REFERENCE_FLOOR_Z).abs() < FLOOR_TOLERANCE,
        "landed at {floor_z}"
    );
}
