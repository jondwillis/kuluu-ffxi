use bevy::math::Vec2;
use kuluu_render::dat_mzb::{
    build_collision_geometry, load_mzb_placed, MzbCollisionGeometry, FLOOR_NORMAL_MIN,
};

/// Northern San d'Oria (zone 231), west of the Bastokan Consulate door. Three reference landing
/// points lie exactly on the shared diagonal edge of coplanar floor triangles (x + depth = 34)
/// or on a step edge, where the reference stands on the floor. Skips without a retail DAT
/// install.
const ZONE: u16 = 231;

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

fn top_floor(geom: &MzbCollisionGeometry, x: f32, depth: f32) -> Option<f32> {
    geom.ground_raycast_all(Vec2::new(x, -depth))
        .iter()
        .find(|(_, n)| n.y >= FLOOR_NORMAL_MIN)
        .map(|(h, _)| *h)
}

#[test]
fn edge_columns_ground_on_the_raised_platform() {
    let Some(geom) = collision() else {
        return;
    };
    for (x, depth, height) in [
        (29.165, 4.835, 2.0),
        (30.2, 3.8, 2.0),
        (27.0, 7.0, 1.75),
        (32.4, 1.6, 2.0),
    ] {
        let found = top_floor(&geom, x, depth).expect("no floor");
        assert!((found - height).abs() < 0.01, "({x},{depth}) -> {found}");
    }
}

#[test]
fn a_column_past_the_platform_keeps_the_low_floor() {
    let Some(geom) = collision() else {
        return;
    };
    let found = top_floor(&geom, 24.0, 10.0).expect("no floor");
    assert!(found.abs() < 0.3, "(24,10) -> {found}");
}
