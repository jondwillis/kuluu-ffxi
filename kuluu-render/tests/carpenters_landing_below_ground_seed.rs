use bevy::math::Vec2;
use kuluu_render::dat_mzb::{build_collision_geometry, load_mzb_placed, MzbCollisionGeometry};

/// Carpenters' Landing (zone 2) after a cross-zone `!pos -181 1 -131.6 2`. The requested
/// height 1 lies below the ground surface, which the reference settles near wire z -1.2.
/// Skips without a retail DAT install.
const ZONE: u16 = 2;
const SEED: [f32; 3] = [-181.0, -131.6, 1.0];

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
fn zone_two_resolves_to_a_dat_file_with_collision() {
    let Some(geom) = collision() else {
        return;
    };
    assert!(geom.source_file_id().is_some());
}

#[test]
fn below_ground_zone_in_seed_lands_on_the_floor() {
    let Some(geom) = collision() else {
        return;
    };
    let [x, y, z] = SEED;
    let seeded = geom
        .ground_seed_wire_z(x, y, z)
        .expect("the seed found no floor");
    eprintln!("carpenters landing seeded floor wire z = {seeded}");
    assert!(
        (seeded - -1.2).abs() < 1.0,
        "the seed must settle near the observed floor, got {seeded}"
    );
}
