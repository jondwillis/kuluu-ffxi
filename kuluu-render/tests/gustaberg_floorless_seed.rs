use kuluu_render::dat_mzb::{
    build_collision_geometry, load_mzb_placed, MzbCollisionGeometry, SeedResolution,
};

/// North Gustaberg (zone 106) after `!pos -290 102 380 106`. The reference holds the
/// requested height over sky. Skips without a retail DAT install.
const ZONE: u16 = 106;
const SEED: [f32; 3] = [-290.0, 380.0, 102.0];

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
fn gustaberg_river_seed_is_floorless() {
    let Some(geom) = collision() else {
        return;
    };
    let [x, y, z] = SEED;
    for (h, n) in geom.ground_raycast_all(bevy::math::Vec2::new(x, -y)) {
        eprintln!("column hit bevy y {h} normal {n:?}");
    }
    let resolution = geom.ground_seed_resolution(x, y, z);
    eprintln!("resolution {resolution:?}");
    assert_eq!(resolution, SeedResolution::Floorless);
}

/// `!pos 180 255 1.9 106` places the seed over a column with no collision surface at all.
/// The reference holds that height and refuses a 2 s walk there too, so the Kuluu travel
/// hold must cover `Unresolved` as well as `Floorless`.
#[test]
fn gustaberg_empty_column_seed_is_unresolved() {
    let Some(geom) = collision() else {
        return;
    };
    let [x, y, z] = [180.0f32, 1.9, 255.0];
    assert!(geom
        .ground_raycast_all(bevy::math::Vec2::new(x, -y))
        .is_empty());
    assert_eq!(
        geom.ground_seed_resolution(x, y, z),
        SeedResolution::Unresolved
    );
}
