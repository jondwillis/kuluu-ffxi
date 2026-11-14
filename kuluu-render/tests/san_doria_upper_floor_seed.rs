use bevy::math::Vec2;
use kuluu_render::dat_mzb::{
    build_collision_geometry, load_mzb_placed, MzbCollisionGeometry, FLOOR_NORMAL_MIN,
};

/// Southern San d'Oria (zone 230) at the Leathercraft guild. The upper floor
/// lies at wire z = -8.8 over the ground floor at z = -1.0. Its edge lies
/// between wire y = 14.0 and 14.1 at x = -187.5. Skips without a retail DAT
/// install.
const ZONE: u16 = 230;
const X: f32 = -187.5;
const UPPER_WIRE_Z: f32 = -8.8;
const GROUND_WIRE_Z: f32 = -1.0;
/// Beside the guild merchant, over both floors.
const OVER_BOTH_Y: f32 = 15.5;
/// Past the upper floor edge, over the ground floor only.
const PAST_EDGE_Y: f32 = 13.2;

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

fn floor_count(geom: &MzbCollisionGeometry, y: f32) -> usize {
    geom.ground_raycast_all(Vec2::new(X, -y))
        .iter()
        .filter(|(_, n)| n.y >= FLOOR_NORMAL_MIN)
        .count()
}

#[test]
fn an_upper_floor_placement_stays_on_the_upper_floor() {
    let Some(geom) = collision() else {
        return;
    };
    assert_eq!(floor_count(&geom, OVER_BOTH_Y), 2);
    let seeded = geom
        .ground_seed_wire_z(X, OVER_BOTH_Y, UPPER_WIRE_Z)
        .expect("the seed found no floor");
    assert!(
        (seeded - UPPER_WIRE_Z).abs() < 1e-2,
        "the seed must keep the upper floor, got {seeded}"
    );
}

#[test]
fn a_placement_past_the_upper_floor_edge_lands_on_the_ground_floor() {
    let Some(geom) = collision() else {
        return;
    };
    assert_eq!(floor_count(&geom, PAST_EDGE_Y), 1);
    let seeded = geom
        .ground_seed_wire_z(X, PAST_EDGE_Y, UPPER_WIRE_Z)
        .expect("the seed found no floor");
    assert!(
        (seeded - GROUND_WIRE_Z).abs() < 1e-2,
        "only the ground floor lies under this column, got {seeded}"
    );
}
