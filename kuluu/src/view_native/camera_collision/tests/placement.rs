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

/// North Gustaberg `!pos -212.9 Y 459.4 106` at Y 9 and 11.5 asks for a point 1.98 and 4.48 yalms
/// under the floor. The reference eye rests behind the player, 3.0 back and 0.17 up
/// (docs/charts/camera-ceiling-collision.md, "The ticks of a placement's first frames"). At 6.98
/// yalms under, the eye that starts from the sent point ends folded onto the look point, so it
/// starts from the feet.
#[test]
fn a_seed_far_under_the_floor_rests_the_eye_behind_the_player() {
    let floor = || [slab_behind(-2.0, 0.0), slab_behind(3.0, 0.0)].concat();
    let out = Vec3::new(-3.0, EYE_CLEARANCE, 0.0);
    for (seed, world, reference) in [
        (-1.983, level_slab(0.0).to_vec(), out),
        (-4.48, level_slab(0.0).to_vec(), out),
        (-4.48, floor(), out),
        (-6.98, level_slab(0.0).to_vec(), Vec3::new(-4.0, 2.64, 0.0)),
    ] {
        let [_, _, rest] = eyes_after_placement(seed, world);
        assert!(
            rest.distance(reference) < 0.05,
            "{rest} against {reference} from seed {seed}"
        );
    }
}

/// The same placements against the zone's own collision, with the level seed of Y 7.0. Skips without
/// a retail DAT.
#[test]
fn the_north_gustaberg_placements_rest_the_eye_where_the_reference_does() {
    const NORTH_GUSTABERG: u16 = 106;
    let Some(triangles) = zone_camera_triangles(NORTH_GUSTABERG) else {
        return;
    };
    let feet = from_ffxi(-212.9, 7.0169, 459.4);
    for (sent, reference) in [
        (7.0, Vec3::new(-4.0, 2.64, 0.0)),
        (9.0, Vec3::new(-3.0, EYE_CLEARANCE, 0.0)),
        (11.5, Vec3::new(-3.0, EYE_CLEARANCE, 0.0)),
    ] {
        let world = CollisionBvh::from_world_triangles(triangles.clone());
        let seed = from_ffxi(-212.9, sent, 459.4);
        let [_, _, rest] = eyes_after_teleport(seed, feet, 0, world);
        let eye = rest - feet;
        assert!(
            eye.distance(reference) < 0.05,
            "{eye} against {reference} from sent height {sent}"
        );
    }
}

/// A placement inside the zone seats on the sent height as a zone-in does, also with the eye under
/// the floor.
#[test]
fn a_placement_in_the_zone_far_under_the_floor_seats_on_the_sent_height() {
    for ticks in [2, 4] {
        let eye = rest_after_leaving_a_near_spot(1.14, -4.48, false, ticks);
        assert!(
            eye.distance(Vec3::new(-3.0, EYE_CLEARANCE, 0.0)) < 0.05,
            "{eye} at {ticks} ticks"
        );
    }
}

/// A slab at `height` that reaches 8 yalms along x and 5 along z on each side of the origin.
fn level_slab(height: f32) -> [[Vec3; 3]; 2] {
    let corner = |x: f32, z: f32| Vec3::new(x, height, z);
    [
        [corner(-8.0, -5.0), corner(8.0, -5.0), corner(8.0, 5.0)],
        [corner(-8.0, -5.0), corner(8.0, 5.0), corner(-8.0, 5.0)],
    ]
}

/// Whitegate Silver Sea berth, `!pos 20 2 152 50`: the floor is 1.289 down, the sent point 0.711
/// under it and a lower surface 3.363 down. The reference's first ray meets the floor from below
/// and folds the eye beside the look point. The eye then comes out 3.0 back and rests on the
/// floor's clearance (docs/camera-berth-under-floor-placement-implement-d433-w196-20261227.json).
#[test]
fn a_seed_just_under_the_floor_folds_the_eye_as_the_reference_does() {
    let world = [level_slab(0.0), level_slab(-2.074)].concat();
    let [_, arrival, rest] = eyes_after_placement(-0.711, world);
    // The arrival solve runs the placement's frames at once, so the eye is still on its way out.
    for (eye, back) in [(arrival, 2.0..3.01), (rest, 2.95..3.01)] {
        assert!(back.contains(&Vec2::new(eye.x, eye.z).length()), "{eye}");
        assert!((eye.y - EYE_CLEARANCE).abs() < 0.02, "{eye}");
    }
}

/// The look point heights over the feet, from a placement `seed` over them, on frames of `ticks`.
fn rise_heights(seed: f32, ticks: &PlacementTicks) -> Vec<f32> {
    let look = Vec3::Y * 1.14;
    placement_rise(Vec3::Y * seed, look, look.y, ticks)
        .map(|(_, rising)| rising.y)
        .collect()
}

/// The frames of the recorded run at Dangruf Wadi, after a shorter load than
/// [`PLACEMENT_RISE_TICKS`] stands for.
const SHORT_LOAD: PlacementTicks = [3.0, 3.0, 3.0, 3.0, 2.0, 2.0, 2.0, 2.0, 2.0];

/// The frames of the recorded run at Ru'Lude Gardens rotation 224, whose third rise frame ran 4 ticks.
const SLOW_THIRD_FRAME: PlacementTicks = [3.0, 3.0, 3.0, 4.0, 2.0, 2.0, 2.0, 2.0, 2.0];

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
        (-0.061, &SHORT_LOAD, dangruf.as_slice()),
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
/// The reference rests 3.0 back and 1.935 up, with its first frames 3 or 4 ticks long.
#[test]
fn a_pull_in_during_the_placement_rise_pushes_back_out() {
    let bvh = CollisionBvh::from_world_triangles(wall_behind(1.942, 1.75, 1.9).to_vec());
    let chase = ChaseCamera::default();
    let placement = Placement {
        base: Vec3::Y * -0.098,
        offset: Vec3::new(-chase.pitch.cos(), chase.pitch.sin(), 0.0) * chase.orbit_radius(),
    };
    for ticks in [PLACEMENT_RISE_TICKS, SHORT_LOAD, SLOW_THIRD_FRAME] {
        let trail = &mut EyeTrail::default();
        let (eye, _) = settle_placement(placement, Vec3::Y * 1.14, 1.14, &ticks, true, trail, &bvh)
            .expect("the face moves the eye");
        assert!((eye.x + 3.0).abs() < 0.1, "{eye} on {ticks:?}");
        assert!((eye.y - 1.935).abs() < 0.1, "{eye} on {ticks:?}");
    }
}

/// The camera triangles of `zone`, or `None` without a retail DAT.
fn zone_camera_triangles(zone: u16) -> Option<Vec<[Vec3; 3]>> {
    let root = ffxi_dat::archive::open_test_install()?;
    bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
    let file_id = zone_file(zone);
    let (submeshes, instances) =
        kuluu_render::dat_mzb::load_mzb_placed(&root, file_id, None).expect("load the zone");
    let block =
        kuluu_render::dat_mzb::build_collision_geometry(&submeshes, &instances, Some(file_id));
    Some(kuluu_render::dat_mzb::MzbCollisionGeometry::from_block(block).camera_triangles())
}

fn zone_file(zone: u16) -> u32 {
    ffxi_dat::zone_dat::zone_id_to_mzb_file_id(zone).expect("the zone has a DAT")
}

const BASTOK_MINES: u16 = 234;
const RALA_WATERWAYS: u16 = 258;

/// The eye at rest after a `!pos` from Bastok Mines to `seed` in Rala Waterways, whose body settles
/// on `feet`. The collision tree of Bastok Mines is still there when the camera seats, and `world`
/// replaces it later. With `repeated`, a second zone-in seats the camera again once the body has
/// landed.
fn rest_after_a_zone_change(seed: Vec3, feet: Vec3, world: Vec<[Vec3; 3]>, repeated: bool) -> Vec3 {
    let tree = |triangles: Vec<[Vec3; 3]>, zone: u16| {
        let bvh = CollisionBvh::from_world_triangles(triangles).with_source_file(zone_file(zone));
        ZoneCollisionBvh(Some(bvh))
    };
    let (mut app, player, camera) = lock_app(false, seed, Vec3::Z * 50.0);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .zone_id = Some(RALA_WATERWAYS);
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        TEST_FRAME * 2,
    ));
    app.insert_resource(tree(wall_behind(500.0, 0.0, 1.0).to_vec(), BASTOK_MINES));
    app.world_mut().entity_mut(player).insert(BakedActor {
        min_mesh_y: 0.0,
        actor_height: 1.9,
        skeleton_span: Some(1.9),
        riding_span: None,
    });
    app.update();
    app.world_mut().resource_mut::<ChaseCamera>().snap_to_anchor = true;
    app.update();
    app.world_mut()
        .get_mut::<Transform>(player)
        .unwrap()
        .translation = feet;
    if repeated {
        eye_after(&mut app, camera, 5);
        let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
        chase.seat_rise = seed.y - feet.y;
        chase.snap_to_anchor = true;
    }
    eye_after(&mut app, camera, 45);
    app.insert_resource(tree(world, RALA_WATERWAYS));
    eye_after(&mut app, camera, 90)
}

/// The Rala Waterways corridor as two slabs
/// (docs/charts/camera-ceiling-collision.md): the seed lies 0.767 under the floor and the ceiling
/// 5.183 over it. The reference eye rests 3.0 back on the floor's clearance. From a seed on the
/// floor that ceiling leaves the eye on its placement pose, and one 2.0 over the floor holds it on
/// the ceiling's clearance.
#[test]
fn a_zone_change_settles_the_eye_from_the_seed_and_under_the_ceiling() {
    for (ceiling, seed, reference) in [
        (5.183, -0.767, Vec3::new(-3.0, EYE_CLEARANCE, 0.0)),
        (5.183, 0.0, Vec3::new(-4.0, 2.64, 0.0)),
        (2.0, 0.0, Vec3::new(-3.0, 2.0 - EYE_CLEARANCE, 0.0)),
    ] {
        for repeated in [false, true] {
            let corridor = [level_slab(0.0), level_slab(ceiling)].concat();
            let eye = rest_after_a_zone_change(Vec3::Y * seed, Vec3::ZERO, corridor, repeated);
            assert!(
                eye.distance(reference) < 0.05,
                "{eye} from seed {seed} under a ceiling at {ceiling}, repeated {repeated}"
            );
        }
    }
}

/// Rala Waterways `!pos -267 -5 -380 258` against the zone's own collision. The recorded reference
/// eye rests at (-270, -5.9375, -380) (docs/charts/camera-ceiling-collision.md). Skips without a
/// retail DAT.
#[test]
fn the_rala_waterways_corridor_rests_the_eye_where_the_reference_does() {
    let Some(triangles) = zone_camera_triangles(RALA_WATERWAYS) else {
        return;
    };
    let seed = from_ffxi(-267.0, -5.0, -380.0);
    let feet = from_ffxi(-267.0, -5.7675, -380.0);
    let reference = from_ffxi(-270.0, -5.9375, -380.0);
    for repeated in [false, true] {
        let eye = rest_after_a_zone_change(seed, feet, triangles.clone(), repeated);
        assert!(
            eye.distance(reference) < 0.15,
            "{eye} against {reference}, repeated {repeated}"
        );
    }
}

/// Every recorded Ru'Lude Gardens placement, run through the camera against the zone's own
/// collision, which arrives late (docs/camera-zone-in-collision-seat-observations-20261223.json).
/// Index 7 is rotation 224, index 9 the overhang. Skips without a retail DAT.
#[test]
fn late_collision_rests_the_eye_at_the_recorded_rulude_placements() {
    const RULUDE: u16 = 243;
    const LOOK_OVER_FEET: f32 = 1.14;
    let Some(triangles) = zone_camera_triangles(RULUDE) else {
        return;
    };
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

/// The closed door box `_260` in Hazhalm Testing Grounds (zone 78), as its RID entry gives it.
fn hazhalm_door_box() -> ffxi_dat::zone_interaction::ZoneInteraction {
    ffxi_dat::zone_interaction::ZoneInteraction {
        position: [486.0, -227.6, -20.0],
        orientation: [0.0, std::f32::consts::PI, 0.0],
        size: [0.3, 3.2, 5.0],
        source_id: ffxi_dat::datid::DatId(*b"_260"),
        ..cargo_ship_door_box()
    }
}

/// The camera at rest after a `!pos` to the centre of [`hazhalm_door_box`] with `heading`, 1.5 over
/// the floor the body lands on, on frames of `ticks` clock ticks.
fn app_in_the_hazhalm_door(heading: u8, ticks: u32) -> (App, Entity) {
    let (mut app, player, camera) = lock_app(false, hazhalm_seed(), Vec3::Z * 50.0);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_pos
        .heading = heading;
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        TEST_FRAME * ticks,
    ))
    .insert_resource(CameraDoorBoxes::from_closed(vec![hazhalm_door_box()]));
    app.world_mut().entity_mut(player).insert(BakedActor {
        min_mesh_y: 0.0,
        actor_height: 1.9,
        skeleton_span: Some(1.9),
        riding_span: None,
    });
    app.update();
    app.world_mut().resource_mut::<ChaseCamera>().snap_to_anchor = true;
    app.update();
    app.world_mut()
        .get_mut::<Transform>(player)
        .unwrap()
        .translation = hazhalm_feet();
    eye_after(&mut app, camera, 45);
    let floor = level_slab(0.0).map(|triangle| triangle.map(|p| p + hazhalm_feet()));
    app.insert_resource(ZoneCollisionBvh(Some(CollisionBvh::from_world_triangles(
        floor.to_vec(),
    ))));
    eye_after(&mut app, camera, 60);
    (app, camera)
}

fn hazhalm_seed() -> Vec3 {
    from_ffxi(486.0, -227.6, -20.0)
}

fn hazhalm_feet() -> Vec3 {
    from_ffxi(486.0, -226.1, -20.0)
}

/// The first frame of the reference's camera after `!pos 486 -227.6 -20 78`, inside the closed door
/// `_260`: the first hit carries the eye past the look point and the last test brings it back
/// (docs/charts/camera-ceiling-collision.md).
#[test]
fn a_placement_inside_a_closed_door_ends_its_first_frame_behind_the_look_point() {
    let doors = CameraDoorBoxes::from_closed(vec![hazhalm_door_box()]);
    let zone = CollisionBvh::from_world_triangles(Vec::new());
    let world = CameraWorld {
        zone: &zone,
        doors: doors.bvh(),
        furniture: &[],
    };
    let chase = ChaseCamera::default();
    let look = hazhalm_seed() + Vec3::Y * PLACEMENT_LOOK_RISE;
    let seat = look + Vec3::new(-chase.pitch.cos(), chase.pitch.sin(), 0.0) * chase.orbit_radius();
    let trail = &mut EyeTrail::default();
    let met = meet_terrain(seat, seat, look, 0.0, false, trail, &world);
    assert!(met.x > look.x, "the first hit carries the eye past: {met}");
    let eye = finish_free_eye(Some(seat), met, look, &world);
    let reference = from_ffxi(485.9627, -228.114, -20.0);
    assert!(eye.distance(reference) < 0.001, "{eye} against {reference}");
}

/// The recorded reference eye rests at x 485.95 for heading 0, behind the player. The side must not
/// depend on the frame length: 4 ticks is the 15 FPS trial launch.
#[test]
fn a_placement_inside_a_closed_door_rests_the_eye_behind_the_player() {
    for ticks in [2, 4] {
        for (heading, side) in [(0, -1.0), (128, 1.0)] {
            let (app, camera) = app_in_the_hazhalm_door(heading, ticks);
            let eye = camera_of(&app, camera).translation - hazhalm_feet();
            let rest = Vec3::new(0.05 * side, 1.14, 0.0);
            assert!(
                eye.distance(rest) < 0.01,
                "{eye} against {rest} for heading {heading} at {ticks} ticks"
            );
        }
    }
}

/// The closed door box `_6lj` of Metalworks (zone 237), a yalm cube that hangs in the west lift's
/// shaft, as its RID entry gives it.
fn lift_shaft_box() -> ffxi_dat::zone_interaction::ZoneInteraction {
    ffxi_dat::zone_interaction::ZoneInteraction {
        position: [-56.1264, -14.2216, -11.9885],
        orientation: [0.0; 3],
        size: [1.0; 3],
        source_id: ffxi_dat::datid::DatId(*b"_6lj"),
        ..cargo_ship_door_box()
    }
}

/// Metalworks `!pos -56 -13.1 -12`, over the lift deck at -9.98. The box starts just over the sent
/// point's look point. The recorded reference eye rests 4.0 back and 5.12 over the feet
/// (docs/charts/movement-lift-boarding.md). The frame length must not pull it in: 2.3 ticks is a
/// loaded 30 FPS launch and 4 a 15 FPS one.
#[test]
fn a_placement_over_a_lift_deck_keeps_the_eye_clear_of_the_box_in_the_shaft() {
    const SENT: f32 = -13.1;
    const DECK: f32 = -9.983;
    let feet = from_ffxi(-56.0, DECK, -12.0);
    for ticks in [2.0, 2.3, 3.0, 4.0] {
        let (mut app, player, camera) = lock_app(false, feet, Vec3::Z * 50.0);
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            TEST_FRAME.mul_f32(ticks),
        ))
        .insert_resource(CameraDoorBoxes::from_closed(vec![lift_shaft_box()]))
        .insert_resource(ZoneCollisionBvh(Some(CollisionBvh::from_world_triangles(
            Vec::new(),
        ))));
        app.world_mut().entity_mut(player).insert(BakedActor {
            min_mesh_y: 0.0,
            actor_height: 1.9,
            skeleton_span: Some(1.9),
            riding_span: None,
        });
        eye_after(&mut app, camera, 60);
        {
            let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
            chase.seat_behind(kuluu_render::yaw_for_server_heading(0));
            chase.snap_in_zone = true;
            chase.seat_rise = DECK - SENT;
        }
        let eye = eye_after(&mut app, camera, 90) - feet;
        assert!(
            eye.distance(Vec3::new(-4.0, 5.12, 0.0)) < 0.05,
            "{eye} at {ticks} ticks"
        );
    }
}

/// A harness pose request reads back the yaw it asked for, also where a closed door holds the eye
/// nearer the look point than its standoffs.
#[test]
fn a_posed_yaw_inside_a_closed_door_reads_back_as_requested() {
    use std::f32::consts::{FRAC_PI_2, PI};
    let (mut app, camera) = app_in_the_hazhalm_door(0, 4);
    let read_back = |app: &mut App| {
        for yaw in [FRAC_PI_2, -FRAC_PI_2, 0.8, -2.3] {
            let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
            chase.yaw = yaw;
            chase.pitch = 0.0;
            chase.seat_pose = true;
            eye_after(app, camera, 25);
            let read = app.world().resource::<ChaseCamera>().yaw;
            let off = (read - yaw + PI).rem_euclid(2.0 * PI) - PI;
            assert!(off.abs() < 0.1, "asked {yaw}, read {read}");
        }
    };
    read_back(&mut app);

    // The same with the look point exactly on a wall plane.
    let plane = wall_behind(0.0, -0.5, 3.5).map(|triangle| triangle.map(|p| p + hazhalm_feet()));
    app.insert_resource(CameraDoorBoxes::from_closed(Vec::new()))
        .insert_resource(ZoneCollisionBvh(Some(CollisionBvh::from_world_triangles(
            plane.to_vec(),
        ))));
    read_back(&mut app);
}

/// Western Adoulin (-84, 18), height 2.85: the player stands exactly on a wall plane, with a wall 0.4
/// to the east and one 0.579 to the west. The recorded reference eye rests 0.2 behind the player at
/// headings 0 and 128 (docs/open-world-leftovers-paired-observations-survey-b64a-w42-20261227.json).
#[test]
fn a_look_point_on_a_wall_plane_rests_the_eye_behind_the_player() {
    const WESTERN_ADOULIN: u16 = 256;
    let slot = [(0.0, -0.5, 3.5), (-0.4, 0.0, 3.4), (0.579, -0.5, 3.65)]
        .map(|(back, bottom, top)| wall_behind(back, bottom, top))
        .concat();
    let slot = [slot, level_slab(0.0).to_vec()].concat();
    let in_zone = from_ffxi(-84.0, 2.85, 18.0);
    let mut places = vec![(Vec3::ZERO, slot)];
    places.extend(zone_camera_triangles(WESTERN_ADOULIN).map(|triangles| (in_zone, triangles)));
    for (feet, triangles) in places {
        for (heading, side) in [(0, -1.0), (128, 1.0)] {
            let world = CollisionBvh::from_world_triangles(triangles.clone());
            let [_, _, eye] = eyes_after_teleport(feet, feet, heading, world);
            let rest = Vec3::new(0.2 * side, 1.14, 0.0);
            assert!(
                (eye - feet).distance(rest) < 0.01,
                "{} against {rest} for heading {heading}",
                eye - feet
            );
        }
    }
}

/// Seats the camera by a placement in the zone at the origin, `seed` over the feet, for a body whose
/// look point stands `look` over them. With `near`, a wall holds the eye inside the inner distance
/// until the placement, which leads to open ground. Frames last `ticks`. Returns the rested eye.
fn rest_after_leaving_a_near_spot(look: f32, seed: f32, near: bool, ticks: u32) -> Vec3 {
    let span = look / kuluu_render::nameplate_locator::ANCHOR_SPAN_SCALE;
    let (mut app, player, camera) = lock_app(false, Vec3::ZERO, Vec3::Z * 50.0);
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        TEST_FRAME * ticks,
    ));
    app.world_mut().entity_mut(player).insert(BakedActor {
        min_mesh_y: 0.0,
        actor_height: span,
        skeleton_span: Some(span),
        riding_span: Some(span),
    });
    let ground = |walls: &[[Vec3; 3]]| {
        let triangles = [walls, &level_slab(0.0)].concat();
        ZoneCollisionBvh(Some(CollisionBvh::from_world_triangles(triangles)))
    };
    let wall = wall_behind(if near { 2.0 } else { 7.0 }, -1.0, 9.0);
    app.insert_resource(ground(&wall));
    let before = eye_after(&mut app, camera, 60);
    assert_eq!(
        Vec2::new(before.x, before.z).length() < 3.0,
        near,
        "{before}"
    );
    app.insert_resource(ground(&[]));
    {
        let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
        chase.seat_behind(kuluu_render::yaw_for_server_heading(0));
        chase.snap_in_zone = true;
        chase.seat_rise = seed;
    }
    let eye = eye_after(&mut app, camera, 90);
    assert_eq!(app.world().resource::<ChaseCamera>().seat_rise, 0.0);
    eye
}

/// The reference's placement keeps the height holdoff of the spot before, so the eye misses the
/// first part of the look point's rise (docs/charts/camera-mounted-settle.md, "The height holdoff
/// outlives the placement"). On foot at 15 FPS the recorded eye rests 2.202 up. The mounted eye, sent
/// 0.17 under the floor, misses the whole rise and rests 1.83 up. From a spot at full distance both
/// ride it.
#[test]
fn a_placement_from_a_near_spot_keeps_the_eye_off_the_rise_as_the_reference_does() {
    const STANDING: f32 = 1.14;
    const MOUNTED: f32 = 2.10;
    for (look, seed, near, ticks, up) in [
        (STANDING, 0.0, true, 4, 2.202),
        (STANDING, 0.0, true, 2, 2.114),
        (STANDING, 0.0, false, 4, 2.64),
        (MOUNTED, -0.17, true, 2, 1.83),
        (MOUNTED, -0.17, true, 4, 1.83),
        (MOUNTED, -0.17, false, 2, 3.6),
    ] {
        let eye = rest_after_leaving_a_near_spot(look, seed, near, ticks);
        assert!(
            eye.distance(Vec3::new(-4.0, up, 0.0)) < 0.02,
            "{eye} against {up} up for look {look}, near {near}, {ticks} ticks"
        );
    }
}

/// West Ronfaure (-202, 195) facing north with the locked rabbit 6.5 ahead, placed again on the same
/// spot (docs/unplanned-login-a-paired-observations-survey-b64a-w37-20261227.json). The recorded
/// reference eye rests 3.186 south and 1.77 up at pitch 11.1. A camera that first rode the look
/// point's rise rested 2.32 up at 16.1.
#[test]
fn a_placement_under_a_lock_seats_the_locked_camera_low() {
    const SEED: f32 = -0.07;
    const LOOK: f32 = 0.507;
    const RECORDED: Vec3 = Vec3::new(-0.022, 1.77, 3.186);
    let target = Vec3::new(-0.5, 0.0, -6.5);
    for ticks in [2, 4] {
        let (mut app, player, camera) = lock_app(false, Vec3::ZERO, target);
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            TEST_FRAME * ticks,
        ));
        let span = LOOK / kuluu_render::nameplate_locator::ANCHOR_SPAN_SCALE;
        let body = BakedActor {
            min_mesh_y: 0.0,
            actor_height: span,
            skeleton_span: Some(span),
            riding_span: None,
        };
        app.world_mut().entity_mut(player).insert(body);
        let mut others = app
            .world_mut()
            .query_filtered::<Entity, With<kuluu_render::components::WorldEntity>>();
        let rabbit = others.iter(app.world()).next().unwrap();
        app.world_mut().entity_mut(rabbit).insert(body);
        app.world_mut()
            .resource_mut::<kuluu_render::lock_on::LockOn>()
            .target_id = Some(7);
        eye_after(&mut app, camera, 60);
        {
            let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
            chase.seat_behind(0.0);
            chase.snap_in_zone = true;
            chase.seat_rise = SEED;
        }
        let eye = eye_after(&mut app, camera, 90);
        assert!(
            eye.distance(RECORDED) < 0.05,
            "{eye} against {RECORDED} at {ticks} ticks"
        );
        let pitch = -camera_of(&app, camera).forward().y.asin().to_degrees();
        assert!((pitch - 11.1).abs() < 0.5, "{pitch} at {ticks} ticks");
    }
}

#[test]
fn a_body_put_on_its_floor_after_the_seat_takes_the_rig_down() {
    // The East Ronfaure gate, sent 3.0 over the floor: the reference rests 2.64 over the feet
    // (docs/charts/zone-arrival-floor.md). The rig already stands on the seed here.
    let (mut app, player, camera) = lock_app(false, Vec3::Y * 3.0, Vec3::Z * 50.0);
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        TEST_FRAME * 2,
    ));
    app.world_mut().entity_mut(player).insert(BakedActor {
        min_mesh_y: 0.0,
        actor_height: 1.9,
        skeleton_span: Some(1.9),
        riding_span: None,
    });
    app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
    app.world_mut().resource_mut::<ChaseCamera>().snap_to_anchor = true;
    for _ in 0..5 {
        app.update();
    }
    app.world_mut()
        .get_mut::<Transform>(player)
        .unwrap()
        .translation = Vec3::ZERO;
    app.world_mut().resource_mut::<ChaseCamera>().snap_to_anchor = true;
    for _ in 0..90 {
        app.update();
    }
    let eye = camera_of(&app, camera).translation;
    assert!((eye.y - 2.64).abs() < 0.05, "eye={eye:?}");
}

/// A zone-in three yalms over the floor, where the reference rests the eye 5.0 over the feet in
/// every run (docs/charts/zone-arrival-floor.md). The body waits on the sent point for any number
/// of frames of any length, and its skeleton arrives before or after it lands.
#[test]
fn a_seat_over_a_drop_rests_alike_at_every_frame_pattern() {
    const DROP: f32 = 3.0;
    const REFERENCE_UP: f32 = 5.0;
    let ms = std::time::Duration::from_millis;
    let rest = |frames: &[std::time::Duration], loading: usize, skeleton_after: Option<usize>| {
        let (mut app, player, camera) = lock_app(false, Vec3::Y * DROP, Vec3::Z * 50.0);
        app.world_mut()
            .resource_mut::<Time<bevy::time::Virtual>>()
            .set_max_delta(ms(1000));
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
        {
            let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
            chase.snap_to_anchor = true;
            chase.awaiting_floor = true;
        }
        let skeleton = |app: &mut App| {
            app.world_mut().entity_mut(player).insert(BakedActor {
                min_mesh_y: 0.0,
                actor_height: 1.9,
                skeleton_span: Some(1.9),
                riding_span: None,
            });
        };
        let mut times = frames.iter().cycle();
        let mut step = |app: &mut App| {
            let time = *times.next().unwrap();
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(time));
            app.update();
        };
        if skeleton_after.is_none() {
            skeleton(&mut app);
        }
        for _ in 0..loading {
            step(&mut app);
        }
        app.world_mut()
            .get_mut::<Transform>(player)
            .unwrap()
            .translation = Vec3::ZERO;
        {
            let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
            chase.seat_rise = DROP;
            chase.awaiting_floor = false;
        }
        for solve in 0..120 {
            if skeleton_after == Some(solve) {
                skeleton(&mut app);
            }
            step(&mut app);
        }
        camera_of(&app, camera).translation.y
    };
    let even_60 = [TEST_FRAME];
    let even_15 = [TEST_FRAME * 4];
    let uneven = [TEST_FRAME, ms(300), TEST_FRAME * 2, ms(7)];
    for (name, frames) in [
        ("60 Hz", &even_60[..]),
        ("15 Hz", &even_15[..]),
        ("uneven", &uneven[..]),
    ] {
        for loading in [1, 2, 3, 40] {
            for skeleton_after in [None, Some(0), Some(4)] {
                let up = rest(frames, loading, skeleton_after);
                assert!(
                    (up - REFERENCE_UP).abs() < 0.05,
                    "{up} at {name}, {loading} loading frames, skeleton after {skeleton_after:?}"
                );
            }
        }
    }
}

/// A zone-in over a column without collision, as `!pos 234 17 -104 18` in Promyvion - Dem. The body
/// stays on the sent point, and the reference rests the eye 2.64 over the feet there
/// (docs/charts/zone-arrival-floor.md).
#[test]
fn a_seat_over_no_floor_rests_at_the_standing_height() {
    const SENT: f32 = -17.0;
    for loading in [1, 3, 40] {
        let (mut app, player, camera) = lock_app(false, Vec3::Y * SENT, Vec3::Z * 50.0);
        app.world_mut().entity_mut(player).insert(BakedActor {
            min_mesh_y: 0.0,
            actor_height: 1.9,
            skeleton_span: Some(1.9),
            riding_span: None,
        });
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
        {
            let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
            chase.snap_to_anchor = true;
            chase.awaiting_floor = true;
        }
        for _ in 0..loading {
            app.update();
        }
        let seated = camera_of(&app, camera).translation.y - SENT;
        assert!(seated < 2.2, "{seated} while the zone loads");
        app.world_mut().resource_mut::<ChaseCamera>().awaiting_floor = false;
        for _ in 0..120 {
            app.update();
        }
        let up = camera_of(&app, camera).translation.y - SENT;
        assert!((up - 2.64).abs() < 0.05, "{up} after {loading} frames");
    }
}
