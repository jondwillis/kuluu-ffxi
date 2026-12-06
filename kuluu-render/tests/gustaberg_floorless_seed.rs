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

/// `!pos -290 Y 380 106` with Y from 53.0 to 54.0. Wire z grows downward, so these
/// seeds lie under the only floor in the column (collision hit at wire z 39.5).
/// The reference snapped up to that floor from Y 53.9 and held at Y 54.0
/// (docs/floorless-hold-threshold-paired-impl-thr-w56-20261206.json). It read
/// z 39.968 after the walk, at x -300.3.
#[test]
fn gustaberg_seed_under_the_floor_snaps_up_to_14_4_and_holds_at_14_5() {
    let Some(geom) = collision() else {
        return;
    };
    for seed_z in [48.0f32, 53.0, 53.9] {
        let resolution = geom.ground_seed_resolution(-290.0, 380.0, seed_z);
        let SeedResolution::Floor(floor_z) = resolution else {
            panic!("seed z {seed_z} must snap to the floor above it, got {resolution:?}");
        };
        assert!(
            (floor_z - 39.5).abs() < 0.05,
            "seed z {seed_z} snapped to {floor_z}"
        );
    }
    for seed_z in [54.0f32, 54.5] {
        assert_eq!(
            geom.ground_seed_resolution(-290.0, 380.0, seed_z),
            SeedResolution::Floorless,
            "seed z {seed_z} must hold"
        );
    }
}
