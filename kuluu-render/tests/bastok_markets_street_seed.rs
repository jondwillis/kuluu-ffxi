use bevy::math::Vec2;
use kuluu_render::dat_mzb::{build_collision_geometry, load_mzb_placed, MzbCollisionGeometry};

/// Bastok Markets (zone 235) beside Home Point #1. The street lies at wire
/// z = -10.004 over a base plane at z = +8. The server places arrivals at the
/// integer height -10, four millimetres under the street. Skips without a
/// retail DAT install.
const ZONE: u16 = 235;
const SEED: [f32; 3] = [-342.0, -154.0, -10.0];
const STREET_WIRE_Z: f32 = -10.004;
const BASE_WIRE_Z: f32 = 8.0;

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
fn arrival_seed_under_the_street_stands_on_the_street() {
    let Some(geom) = collision() else {
        return;
    };
    let [x, y, z] = SEED;

    let below_seed = geom
        .ground_raycast(Vec2::new(x, -y), -z)
        .expect("the column has a base plane");
    assert!(
        (-below_seed - BASE_WIRE_Z).abs() < 1e-2,
        "a cutoff at the seed height reaches only the base plane, got {below_seed}"
    );

    let seeded = geom
        .ground_seed_wire_z(x, y, z)
        .expect("the seed found no floor");
    assert!(
        (seeded - STREET_WIRE_Z).abs() < 1e-2,
        "the seed must stand on the street, got {seeded}"
    );
}

#[test]
fn seed_above_the_street_settles_on_it() {
    let Some(geom) = collision() else {
        return;
    };
    let [x, y, _] = SEED;
    let seeded = geom
        .ground_seed_wire_z(x, y, -10.2)
        .expect("the seed found no floor");
    assert!(
        (seeded - STREET_WIRE_Z).abs() < 1e-2,
        "a seed above the street must settle on it, got {seeded}"
    );
}
