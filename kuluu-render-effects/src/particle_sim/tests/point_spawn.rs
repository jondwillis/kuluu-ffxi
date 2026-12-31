//! sec2 0x4E / 0x4F point-list spawns (docs/point-list-spawn-observations-20261222.json).

use super::*;
use ffxi_dat::particle_gen::PointSpawn;

const RING: [[f32; 3]; 3] = [[0.5, 0.0, 0.0], [-0.25, 0.0, 0.433], [-0.25, 0.0, -0.433]];
// Clarion Call's effect file and the global effect DAT that holds its list `sann`.
const CLARION_CALL_FILE: &str = "ROM/287/84.DAT";
const GLOBAL_EFFECT_FILE: &str = "ROM/0/0.DAT";
const CLARION_DIR: [u8; 4] = *b"brd_";
const CLARION_GENERATOR: [u8; 4] = *b"ahm0";
const TOLERANCE: f32 = 1e-5;

fn ring_generator(pick: PointPick) -> LiveGenerator {
    let mut d = def(60.0, 1.0, 0);
    d.init_velocity = [0.0; 3];
    d.point_spawn = Some(PointSpawn {
        list: *b"ring",
        pick,
        camera_frame: false,
    });
    let mut g = live(d, f32::MAX);
    g.tracks.spawn_points = Some(RING.to_vec().into());
    g
}

fn emit_one(g: &mut LiveGenerator) {
    let life = g.def.max_life_frames;
    emit(g, life);
}

fn spawned(g: &mut LiveGenerator, count: usize) -> Vec<Vec3> {
    for _ in 0..count {
        emit_one(g);
    }
    g.particles.iter().map(|p| p.pos).collect()
}

#[test]
fn counted_pick_cycles_the_points_in_emission_order() {
    let positions = spawned(&mut ring_generator(PointPick::Counted), RING.len() + 1);
    for (i, pos) in positions.iter().enumerate() {
        let point = Vec3::from_array(RING[(i + 1) % RING.len()]);
        assert!(pos.distance(point) < TOLERANCE, "element {i} at {pos}");
    }
}

#[test]
fn random_pick_stays_on_the_points() {
    let positions = spawned(&mut ring_generator(PointPick::Random), 32);
    let on = |pos: &Vec3, point: &[f32; 3]| pos.distance(Vec3::from_array(*point)) < TOLERANCE;
    assert!(positions.iter().all(|pos| RING.iter().any(|p| on(pos, p))));
    assert!(RING.iter().all(|p| positions.iter().any(|pos| on(pos, p))));
}

#[test]
fn an_empty_point_list_leaves_the_element_at_its_generator() {
    let mut g = ring_generator(PointPick::Counted);
    let assets = ActionAssets {
        point_sets_by_name: [(*b"ring", Vec::new().into())].into_iter().collect(),
        ..default()
    };
    g.tracks = GeneratorTracks::resolve(&g.def, CLARION_DIR, &assets, None).with_point_spawn(
        &g.def,
        CLARION_DIR,
        &assets,
        None,
    );
    assert_eq!(spawned(&mut g, 2), [Vec3::ZERO; 2]);
}

/// Ability file 4644 and item file 56597 leave the name of the list empty.
#[test]
fn a_list_without_a_name_is_the_first_of_the_directory_then_of_the_next_tier() {
    const DIR: [u8; 4] = *b"pc_l";
    let mut g = ring_generator(PointPick::Counted);
    g.def.point_spawn = Some(PointSpawn {
        list: [0; 4],
        pick: PointPick::Counted,
        camera_frame: false,
    });
    let with_lists = |lists: &[f32]| {
        let mut assets = ActionAssets::default();
        for x in lists {
            let points: std::sync::Arc<[[f32; 3]]> = vec![[*x, 0.0, 0.0]].into();
            assets.unnamed.point_sets.note(DIR, &points);
        }
        assets
    };
    let global = with_lists(&[3.0]);
    let points = |assets: &ActionAssets| {
        GeneratorTracks::resolve(&g.def, DIR, assets, None)
            .with_point_spawn(&g.def, DIR, assets, Some(&global))
            .spawn_points
            .map(|points| points[0][0])
    };
    assert_eq!(points(&with_lists(&[1.0, 2.0])), Some(1.0));
    assert_eq!(points(&with_lists(&[])), Some(3.0));
}

// The point lands after the velocity records, so it gives 0x08 no direction.
#[test]
fn the_point_moves_the_element_and_steers_no_velocity() {
    let mut g = ring_generator(PointPick::Counted);
    g.def.relative_velocity = Some(1.0);
    emit_one(&mut g);
    assert_eq!(g.particles[0].vel, Vec3::ZERO);
    assert_eq!(g.particles[0].rel_vel, Vec3::ZERO);
}

// The camera flag lays the point out against the camera, so the attach frame must not turn it.
#[test]
fn camera_frame_point_follows_the_camera_not_the_attach_frame() {
    let world = |frame_rot: Quat| {
        let mut g = ring_generator(PointPick::Counted);
        g.def.point_spawn = g.def.point_spawn.map(|s| PointSpawn {
            camera_frame: true,
            ..s
        });
        g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
        g.frame_rot = frame_rot;
        g.cam_view = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        emit_one(&mut g);
        particle_world(&g, &g.particles[0])
    };
    let expected = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * Vec3::from_array(RING[1]);
    for frame in [Quat::IDENTITY, Quat::from_rotation_y(1.0)] {
        assert!(world(frame).distance(expected) < TOLERANCE);
    }
}

// The reference census holds Clarion Call's three `ahm0` elements on these points, 0.5 yalm out.
#[test]
fn clarion_call_elements_spawn_on_the_global_point_list() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let parse = |file: &str| {
        let bytes = std::fs::read(root.root().join(file)).expect("the install holds the file");
        crate::scheduler_runtime::parse_action_bytes(&bytes).1
    };
    let assets = parse(CLARION_CALL_FILE);
    let global = parse(GLOBAL_EFFECT_FILE);
    let def = assets
        .particle_defs_by_dir
        .get(&(CLARION_DIR, CLARION_GENERATOR))
        .expect("Clarion Call declares ahm0");
    assert_eq!(def.point_spawn.map(|s| s.pick), Some(PointPick::Counted));

    let mut g = live(*def, def.max_life_frames);
    g.tracks = GeneratorTracks::resolve(def, CLARION_DIR, &assets, None).with_point_spawn(
        def,
        CLARION_DIR,
        &assets,
        Some(&global),
    );
    g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
    let positions = spawned(&mut g, RING.len());
    assert_eq!(positions.len(), RING.len());
    for (i, pos) in positions.iter().enumerate() {
        let out = pos.length();
        assert!((out - 0.5).abs() < 1e-3, "element {i} is {out} yalm out");
        for other in &positions[..i] {
            assert!(pos.distance(*other) > 0.8, "{positions:?}");
        }
    }
}
