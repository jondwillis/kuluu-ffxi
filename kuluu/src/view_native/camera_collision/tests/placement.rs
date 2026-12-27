//! Where the eye rests after a placement, with collision that arrives late.

use super::*;

/// Ru'Lude Gardens (-9, 3, 118) rotation 96
/// (docs/camera-zone-in-collision-seat-observations-20261223.json): the reference eye rests 4.0 back
/// and 2.389 up, under an overhang. An eye that rose without collision sits over its edge, and the
/// ray from the look point meets the edge 4.16 out.
#[test]
fn a_late_collision_leaves_the_eye_under_an_overhang_at_the_reference_distance() {
    const EDGE: f32 = 3.889;
    const UNDERSIDE: f32 = 2.559;
    let mut world = wall_behind(EDGE, UNDERSIDE, 6.0).to_vec();
    world.extend(slab_behind(EDGE, UNDERSIDE));
    let look = Vec3::Y * 1.14;
    let [blind, arrival, rest] = eyes_after_placement(0.1, world.clone());
    let edge = CollisionBvh::from_world_triangles(world).ray_cast(
        look,
        (blind - look).normalize(),
        blind.distance(look),
    );
    assert!(edge.is_some(), "the edge hides the risen eye {blind}");
    for eye in [arrival, rest] {
        assert!(
            eye.distance(Vec3::new(-4.0, 2.389, 0.0)) < 0.03,
            "{eye} from {blind}"
        );
    }
}

/// Dangruf Wadi `!pos -213.1 3 93.3`
/// (docs/dangruf-geyser-camera-implement-084c-w68-20261224.json): from the low look point the
/// reference eye comes off a ledge to 3.061 back and 1.148 over the look point. It then rides the
/// rise of the look point, where a settled look point sees over the ledge.
#[test]
fn an_eye_pulled_off_a_ledge_rides_the_rise_of_its_look_point() {
    const SEED: f32 = -0.061;
    const BACK: f32 = 3.061;
    const OVER_LOOK: f32 = 1.148;
    let world = wall_behind(3.529, -1.0, 2.0).to_vec();
    let bvh = CollisionBvh::from_world_triangles(world.clone());
    let chase = ChaseCamera::default();
    let placement = Placement {
        base: Vec3::Y * SEED,
        offset: Vec3::new(-chase.pitch.cos(), chase.pitch.sin(), 0.0) * chase.orbit_radius(),
    };
    let low_look = placement.base + Vec3::Y * PLACEMENT_LOOK_RISE;
    let settle = |look: Vec3| {
        let trail = &mut EyeTrail::default();
        let ticks = &PLACEMENT_RISE_TICKS;
        settle_placement(placement, look, look.y, ticks, true, trail, &bvh)
            .expect("the ledge moves the eye")
            .0
    };
    for look in [low_look, Vec3::Y * 1.14] {
        let eye = settle(look);
        let reference = look + Vec3::new(-BACK, OVER_LOOK, 0.0);
        assert!(eye.distance(reference) < 0.01, "{eye} against {reference}");
    }

    let [blind, arrival, rest] = eyes_after_placement(SEED, world);
    assert!((blind.x + 4.0).abs() < 0.01, "{blind}");
    for eye in [arrival, rest] {
        let reference = Vec3::new(-BACK, 1.14 + OVER_LOOK, 0.0);
        assert!(eye.distance(reference) < 0.01, "{eye} against {reference}");
    }
}

/// North Gustaberg `!pos -212.9 11.5 459.4 106` asks for a point 4.48 yalms under the floor the body
/// lands on. The eye keeps its distance behind the player, as from a seed on that floor.
#[test]
fn a_seed_far_under_the_floor_does_not_fold_the_eye_onto_the_look_point() {
    const SEED: f32 = -4.48;
    let floor = || [slab_behind(-2.0, 0.0), slab_behind(3.0, 0.0)].concat();
    let [_, arrival, rest] = eyes_after_placement(SEED, floor());
    let [_, level_arrival, level_rest] = eyes_after_placement(0.0, floor());
    for (eye, level) in [(arrival, level_arrival), (rest, level_rest)] {
        let back = Vec2::new(eye.x, eye.z).length();
        assert!(back > 3.0, "{eye}");
        assert!(eye.distance(level) < 0.1, "{eye} against {level}");
    }
}

/// Whitegate Silver Sea berth, `!pos 20 2 152 50`: the floor is 1.289 down, the sent point 0.711
/// under it and a lower surface 3.363 down. The reference's first ray meets the floor from below
/// and folds the eye beside the look point. The eye then comes out 3.0 back and rests on the
/// floor's clearance (docs/camera-berth-under-floor-placement-implement-d433-w196-20261227.json).
#[test]
fn a_seed_just_under_the_floor_folds_the_eye_as_the_reference_does() {
    let floor = |height: f32| {
        let corner = |x: f32, z: f32| Vec3::new(x, height, z);
        [
            [corner(-8.0, -5.0), corner(8.0, -5.0), corner(8.0, 5.0)],
            [corner(-8.0, -5.0), corner(8.0, 5.0), corner(-8.0, 5.0)],
        ]
    };
    let world = [floor(0.0), floor(-2.074)].concat();
    let [_, arrival, rest] = eyes_after_placement(-0.711, world);
    // The arrival solve runs the placement's frames at once, so the eye is still on its way out.
    for (eye, back) in [(arrival, 2.0..3.01), (rest, 2.95..3.01)] {
        assert!(back.contains(&Vec2::new(eye.x, eye.z).length()), "{eye}");
        assert!((eye.y - EYE_CLEARANCE).abs() < 0.02, "{eye}");
    }
}

/// The look point heights over the feet, from a placement `seed` over them, on frames of `ticks`.
fn rise_heights(seed: f32, ticks: &[f32]) -> Vec<f32> {
    let look = Vec3::Y * 1.14;
    placement_rise(Vec3::Y * seed, look, look.y, ticks)
        .map(|(_, rising)| rising.y)
        .collect()
}

/// The frames of the recorded run at Ru'Lude Gardens rotation 224, whose third ran 4 ticks.
const SLOW_THIRD_FRAME: [f32; 8] = [3.0, 3.0, 4.0, 2.0, 2.0, 2.0, 2.0, 2.0];

/// The reference's look point after a placement
/// (docs/camera-placement-push-out-rule-implement-084c-w140-20261224.json): the recorded run at
/// Ru'Lude Gardens rotation 224, whose first two rows draw the placement pose, and the one at
/// Dangruf Wadi `!pos -213.1 3 93.3`, whose look heights are recorded in zone axes, y down.
#[test]
fn the_placement_rise_repeats_the_recorded_reference_look_heights() {
    let record: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../docs/camera-placement-push-out-rule-implement-084c-w140-20261224.json"
    ))
    .unwrap();
    let rows = record["reference_index_7"]["rows"].as_array().unwrap();
    let rulude: Vec<f32> = rows[2..10]
        .iter()
        .map(|row| row[1].as_f64().unwrap() as f32)
        .collect();
    const DANGRUF_FEET: f32 = 2.9391;
    let dangruf =
        [2.1106, 1.9411, 1.8661, 1.8409, 1.8258, 1.8165].map(|down: f32| DANGRUF_FEET - down);
    for (seed, ticks, recorded) in [
        (-0.098, &SLOW_THIRD_FRAME, rulude.as_slice()),
        (-0.061, &PLACEMENT_RISE_TICKS, dangruf.as_slice()),
    ] {
        let heights = rise_heights(seed, ticks);
        assert!(heights.len() > recorded.len(), "{heights:?}");
        for (frame, (height, expected)) in heights.iter().zip(recorded).enumerate() {
            assert!(
                (height - expected).abs() < 0.001,
                "frame {frame}: {height} against {expected}"
            );
        }
        assert_eq!(
            heights.last(),
            Some(&1.14),
            "the rise ends on the look point"
        );
    }
}

/// Ru'Lude Gardens rotation 224 as a stand-in: one face that only the ray of the third rise frame
/// meets pulls the eye in to the recorded 1.474, and the 3.0 inner distance pushes it back out.
/// The reference rests 3.0 back and 1.935 up, with that third frame 3 or 4 ticks long.
#[test]
fn a_pull_in_during_the_placement_rise_pushes_back_out() {
    let bvh = CollisionBvh::from_world_triangles(wall_behind(1.942, 1.75, 1.9).to_vec());
    let chase = ChaseCamera::default();
    let placement = Placement {
        base: Vec3::Y * -0.098,
        offset: Vec3::new(-chase.pitch.cos(), chase.pitch.sin(), 0.0) * chase.orbit_radius(),
    };
    for ticks in [PLACEMENT_RISE_TICKS, SLOW_THIRD_FRAME] {
        let trail = &mut EyeTrail::default();
        let (eye, _) = settle_placement(placement, Vec3::Y * 1.14, 1.14, &ticks, true, trail, &bvh)
            .expect("the face moves the eye");
        assert!((eye.x + 3.0).abs() < 0.1, "{eye} on {ticks:?}");
        assert!((eye.y - 1.935).abs() < 0.1, "{eye} on {ticks:?}");
    }
}

/// Every recorded Ru'Lude Gardens placement, run through the camera against the zone's own
/// collision, which arrives late (docs/camera-zone-in-collision-seat-observations-20261223.json).
/// Index 7 is rotation 224, index 9 the overhang. Skips without a retail DAT.
#[test]
fn late_collision_rests_the_eye_at_the_recorded_rulude_placements() {
    const RULUDE: u16 = 243;
    const LOOK_OVER_FEET: f32 = 1.14;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
    let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(RULUDE).expect("zone 243");
    let (submeshes, instances) =
        kuluu_render::dat_mzb::load_mzb_placed(&root, file_id, None).expect("load zone 243");
    let block =
        kuluu_render::dat_mzb::build_collision_geometry(&submeshes, &instances, Some(file_id));
    let triangles =
        kuluu_render::dat_mzb::MzbCollisionGeometry::from_block(block).camera_triangles();
    let record: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../docs/camera-zone-in-collision-seat-observations-20261223.json"
    ))
    .unwrap();
    let number = |value: &serde_json::Value| value.as_f64().unwrap() as f32;
    let mut misses = Vec::new();
    for (index, row) in record["placements"].as_array().unwrap().iter().enumerate() {
        let [x, y, z] = std::array::from_fn(|i| number(&row["placement"][i]));
        let feet_y = y - PLACEMENT_LOOK_RISE + number(&row["first_look"]);
        let feet = from_ffxi(x, feet_y, z);
        let world = CollisionBvh::from_world_triangles(triangles.clone());
        let heading = row["rotation"].as_u64().unwrap() as u8;
        let [_, _, rest] = eyes_after_teleport(from_ffxi(x, y, z), feet, heading, world);
        let look = feet + Vec3::Y * LOOK_OVER_FEET;
        let back = Vec2::new(rest.x - feet.x, rest.z - feet.z).length();
        let up = rest.y - feet.y;
        let pitch = (look.y - rest.y).atan2(back).to_degrees();
        let reference = &row["reference"];
        if (back - number(&reference["distance"])).abs() > 0.15
            || (up - number(&reference["height"])).abs() > 0.15
            || (pitch - number(&reference["pitch"])).abs() > 2.0
        {
            misses.push((index, back, up, pitch));
        }
    }
    assert!(misses.is_empty(), "{misses:?}");
}

/// Ru'Lude Gardens (-12.75, 2.5, 115.5) rotation 0
/// (docs/camera-zone-in-collision-seat-observations-20261223.json): a planter box traps the
/// reference eye level behind it, 1.352 back and 1.139 up. The settled look point sees over the box.
#[test]
fn a_low_box_behind_a_placement_still_traps_the_eye() {
    const FACE: f32 = 1.852;
    const TOP: f32 = 1.25;
    let mut world = wall_behind(FACE, -1.0, TOP).to_vec();
    world.extend(slab_behind(FACE, TOP));
    let [blind, arrival, rest] = eyes_after_placement(-0.098, world);
    assert!((blind.x + 4.0).abs() < 0.01, "{blind}");
    assert!(arrival.x > -FACE && arrival.y < TOP, "{arrival}");
    assert!(
        rest.distance(Vec3::new(-1.352, 1.139, 0.0)) < 0.01,
        "{rest}"
    );
}

/// A Q/E turn made while the zone collision loads moves the camera off its placement pose, so a post
/// behind that pose no longer matters.
#[test]
fn a_rotate_turn_before_the_collision_arrives_keeps_its_bearing() {
    let (mut app, _, camera) = lock_app(false, Vec3::ZERO, Vec3::Z * 50.0);
    app.update();
    app.world_mut().resource_mut::<ChaseCamera>().snap_to_anchor = true;
    app.update();
    owe(&mut app, 0.5);
    for _ in 0..90 {
        app.update();
    }
    let turned = camera_of(&app, camera).translation;
    let post = wall_behind(2.0, -1.0, 5.0)
        .map(|triangle| triangle.map(|p| Vec3::new(p.x, p.y, p.z * 0.1)))
        .to_vec();
    app.insert_resource(ZoneCollisionBvh(Some(CollisionBvh::from_world_triangles(
        post,
    ))));
    app.update();
    let eye = camera_of(&app, camera).translation;
    assert!(turned.z.abs() > 1.0, "the turn swung the eye: {turned}");
    assert!(eye.distance(turned) < 0.01, "{eye} against {turned}");
}
