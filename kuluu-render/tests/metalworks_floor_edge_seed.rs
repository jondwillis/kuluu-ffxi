use bevy::math::Vec2;
use kuluu_render::dat_mzb::{
    build_collision_geometry, load_mzb_placed, MzbCollisionGeometry, FLOOR_NORMAL_MIN,
};

/// Metalworks (zone 237) on the floor edge beside the Smithy Moogle, after `!pos -82.82 2 -28.5 237`.
/// The reference stays at wire z 2 there. Skips without a retail DAT install.
const ZONE: u16 = 237;
const SEED: [f32; 3] = [-82.82, -28.5, 2.0];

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
fn the_floor_edge_beside_the_smithy_moogle_holds_the_floor() {
    let Some(geom) = collision() else {
        return;
    };
    let [x, y, z] = SEED;
    assert!(
        geom.ground_raycast_all(Vec2::new(x, -y))
            .iter()
            .any(|(_, n)| n.y >= FLOOR_NORMAL_MIN),
        "no floor under the edge column"
    );
    let seeded = geom
        .ground_seed_wire_z(x, y, z)
        .expect("the seed found no floor");
    assert!(
        (seeded - z).abs() < 0.1,
        "the seed must stay on the floor surface, got {seeded}"
    );
}
