use super::*;

fn fixture_vec(value: &serde_json::Value) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|i| value[i].as_f64().unwrap() as f32))
}

fn reference_eye_at(rows: &[serde_json::Value], time: f64) -> Vec3 {
    let index = rows
        .iter()
        .position(|row| row["t"].as_f64().unwrap() >= time)
        .unwrap_or(rows.len() - 1)
        .max(1);
    let before = &rows[index - 1];
    let after = &rows[index];
    let share = ((time - before["t"].as_f64().unwrap())
        / (after["t"].as_f64().unwrap() - before["t"].as_f64().unwrap()))
    .clamp(0.0, 1.0) as f32;
    fixture_vec(&before["eye"]).lerp(fixture_vec(&after["eye"]), share)
}

#[test]
fn free_eye_matches_recorded_reference_distance_band() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/reference_eye_band.json")).unwrap();
    // One shared clock alignment, inside the pre-recorded 50 ms tolerance.
    // This never changes production camera timing or per-sample expectations.
    let phase = 0.0075;
    for scenario in fixture["scenarios"].as_array().unwrap() {
        let rows = scenario["samples"].as_array().unwrap();
        let mut lead = fixture_vec(&rows[0]["anchor"]);
        let mut focus = lead;
        let mut eye = fixture_vec(&rows[0]["eye"]);
        let mut height = None;
        for pair in rows.windows(2) {
            let dt = (pair[1]["t"].as_f64().unwrap() - pair[0]["t"].as_f64().unwrap()) as f32;
            (lead, focus) = follow_focus(lead, focus, fixture_vec(&pair[0]["anchor"]), dt);
            let held;
            (eye, held) = follow_free_eye(eye, focus, dt, Vec3::Z, height, false, &mut 0.0);
            height = Some(held);
            let t = pair[1]["t"].as_f64().unwrap() + phase;
            let expected = reference_eye_at(rows, t);
            assert!(
                eye.distance(expected) < 0.03,
                "{} t={}: eye={eye:?}, reference={expected:?}, error={}",
                scenario["name"],
                pair[1]["t"],
                eye.distance(expected)
            );
        }
    }
}

#[test]
fn outer_band_lifts_an_eye_below_the_focus_and_keeps_one_above_it() {
    // The reference walked 5.29 yalms away from an eye 3 yalms back: from
    // 0.966 below the focus the eye rose 0.292, from 0.60 above it 0.004.
    let dt = 1.0 / 30.0;
    for (start_height, rise) in [(-0.966, 0.292), (0.598, 0.0)] {
        let mut player = Vec3::ZERO;
        let (mut lead, mut focus) = (player, player);
        let mut eye = Vec3::new(0.0, start_height, 3.0);
        let mut height = None;
        for frame in 0..90 {
            if frame < 32 {
                player.z -= 5.29 / 32.0;
            }
            (lead, focus) = follow_focus(lead, focus, player, dt);
            let held;
            (eye, held) = follow_free_eye(eye, focus, dt, Vec3::Z, height, false, &mut 0.0);
            height = Some(held);
        }
        assert!(
            (eye.y - start_height - rise).abs() < 0.03,
            "start={start_height}: eye={eye:?}"
        );
        assert!(((eye - focus).length() - FREE_OUTER_DISTANCE).abs() < 0.03);
    }
}

#[test]
fn free_eye_above_the_focus_rides_rises_and_ignores_drops() {
    // A 0.3-yalm curb under a focus 4.5 yalms ahead, inside the band. Below the focus nothing
    // holds the eye, so it ignores the step either way.
    let dt = 1.0 / 30.0;
    for (start_height, step, followed) in [
        (1.5, 0.3, 0.3),
        (1.5, -0.3, 0.0),
        (-0.5, 0.3, 0.0),
        (-0.5, -0.3, 0.0),
    ] {
        let mut player = Vec3::ZERO;
        let (mut lead, mut focus) = (player, player);
        let mut eye = Vec3::new(0.0, start_height, 4.5);
        let mut height = None;
        for frame in 0..90 {
            if frame == 10 {
                player.y += step;
            }
            (lead, focus) = follow_focus(lead, focus, player, dt);
            let held;
            (eye, held) = follow_free_eye(eye, focus, dt, Vec3::Z, height, false, &mut 0.0);
            height = Some(held);
        }
        assert!(
            (eye.y - start_height - followed).abs() < 0.01,
            "start={start_height}, step={step}: eye={eye:?}"
        );
    }
}

#[test]
fn rendered_free_eye_matches_recorded_reference_paths() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/reference_eye_band.json")).unwrap();
    for spring in [false, true] {
        for scenario in fixture["scenarios"].as_array().unwrap() {
            let rows = scenario["samples"].as_array().unwrap();
            let anchor = fixture_vec(&rows[0]["anchor"]);
            let eye = fixture_vec(&rows[0]["eye"]);
            let delta = eye - anchor;
            let (mut app, player, camera) = lock_app(
                spring,
                anchor - Vec3::Y * third_person_anchor_y(None),
                Vec3::ZERO,
            );
            *app.world_mut().resource_mut::<ChaseCamera>() = ChaseCamera {
                yaw: delta.x.atan2(delta.z),
                pitch: delta.y.atan2(Vec2::new(delta.x, delta.z).length()),
                distance: Vec2::new(delta.x, delta.z).length(),
                synced_initial: true,
                ..default()
            };
            app.update();
            for pair in rows.windows(2) {
                let dt = pair[1]["t"].as_f64().unwrap() - pair[0]["t"].as_f64().unwrap();
                app.world_mut()
                    .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                        std::time::Duration::from_secs_f64(dt),
                    ));
                app.world_mut()
                    .get_mut::<Transform>(player)
                    .unwrap()
                    .translation =
                    fixture_vec(&pair[0]["anchor"]) - Vec3::Y * third_person_anchor_y(None);
                app.update();
                let actual = camera_of(&app, camera).translation;
                let expected = reference_eye_at(rows, pair[1]["t"].as_f64().unwrap() + 0.0075);
                assert!(
                    actual.distance(expected) < 0.03,
                    "spring={spring}, {} t={}: actual={actual:?}, reference={expected:?}, error={}",
                    scenario["name"],
                    pair[1]["t"],
                    actual.distance(expected)
                );
            }
        }
    }
}

#[test]
fn free_eye_response_stays_stable_at_30_60_and_120_hz() {
    let run = |hz: u32| {
        let dt = 1.0 / hz as f32;
        let mut lead = Vec3::ZERO;
        let mut focus = lead;
        let mut eye = Vec3::new(0.0, 1.5, 4.0);
        let mut height = None;
        let mut trace = vec![eye];
        for frame in 1..=hz * 8 {
            let t = frame as f32 * dt;
            let z = if t < 1.0 {
                0.0
            } else if t < 2.0 {
                (t - 1.0) * 3.0
            } else if t < 3.0 {
                3.0
            } else if t < 5.0 {
                3.0 - (t - 3.0) * 3.0
            } else {
                -3.0
            };
            (lead, focus) = follow_focus(lead, focus, Vec3::Z * z, dt);
            let held;
            (eye, held) = follow_free_eye(eye, focus, dt, Vec3::Z, height, false, &mut 0.0);
            height = Some(held);
            trace.push(eye);
        }
        trace
    };
    let baseline = run(60);
    for hz in [30, 120] {
        let trace = run(hz);
        // Compare whole paths under one phase, never individual point shifts.
        let error = (-25..=25)
            .map(|offset| {
                let phase = offset as f32 * 0.002;
                trace
                    .iter()
                    .enumerate()
                    .map(|(i, eye)| {
                        let sample = ((i as f32 / hz as f32 + phase) * 60.0)
                            .clamp(0.0, (baseline.len() - 1) as f32);
                        let j = sample.floor() as usize;
                        let expected = baseline[j]
                            .lerp(baseline[(j + 1).min(baseline.len() - 1)], sample.fract());
                        eye.distance(expected)
                    })
                    .fold(0.0_f32, f32::max)
            })
            .fold(f32::INFINITY, f32::min);
        assert!(
            error < 0.03,
            "{hz}Hz path differs by {error} yalms after the allowed 50 ms clock alignment"
        );
    }
}

#[test]
fn a_body_arriving_after_zone_in_reseats_the_camera() {
    // Until the skeleton arrives the anchor stands on the fallback height. The eye is above
    // the focus, where a focus drop would otherwise leave it high.
    let (mut app, player, camera) = lock_app(false, Vec3::ZERO, Vec3::Z * 5.0);
    for _ in 0..30 {
        app.update();
    }
    let before = camera_of(&app, camera).translation;
    let span = 1.9;
    app.world_mut().entity_mut(player).insert(BakedActor {
        min_mesh_y: 0.0,
        actor_height: span,
        skeleton_span: Some(span),
    });
    for _ in 0..30 {
        app.update();
    }
    let after = camera_of(&app, camera).translation;
    let drop = third_person_anchor_y(None)
        - third_person_anchor_y(Some(&BakedActor {
            min_mesh_y: 0.0,
            actor_height: span,
            skeleton_span: Some(span),
        }));
    assert!(drop > 0.1);
    assert!(
        (before.y - after.y - drop).abs() < 1e-3,
        "before={before:?}, after={after:?}, drop={drop}"
    );
    assert!(Vec2::new(before.x - after.x, before.z - after.z).length() < 1e-3);
}

#[test]
fn a_snap_with_a_seat_rise_seats_on_the_seed_and_holds_while_the_focus_drops() {
    // Port San d'Oria seabed, seeds 3.0 and 1.5 over the floor: the reference eye ends 4.98
    // and 3.49 above the feet, 2.35 and 0.86 over its 2.63 for a seed on the floor. This rig
    // stands on the fallback anchor, so the test compares rises over its own floor seat.
    let eye_after_seed = |rise: f32| {
        let (mut app, _, camera) = lock_app(false, Vec3::ZERO, Vec3::Z * 50.0);
        app.update();
        {
            let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
            chase.snap_to_anchor = true;
            chase.seat_rise = rise;
        }
        for _ in 0..90 {
            app.update();
        }
        camera_of(&app, camera).translation
    };
    let floor = eye_after_seed(0.0);
    for (rise, over_floor_seat) in [(3.0, 2.35), (1.5, 0.86)] {
        let eye = eye_after_seed(rise);
        assert!(
            (eye.y - floor.y - over_floor_seat).abs() < 0.2,
            "rise={rise}: eye={eye:?}, floor seat={floor:?}"
        );
    }
}

#[test]
fn a_zone_in_that_drops_the_body_while_loading_ends_on_the_reference_seed_heights() {
    // The live order at 30 FPS: the zone-in snap runs with the body still on the seed, the
    // body drops to the floor later in the load, and the rig takes over once the zone is in.
    // The skeleton span 1.9 gives the live character's 1.14 anchor.
    let eye_after_zone_in = |rise: f32| {
        let (mut app, player, camera) = lock_app(false, Vec3::Y * rise, Vec3::Z * 50.0);
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            TEST_FRAME * 2,
        ));
        app.world_mut().entity_mut(player).insert(BakedActor {
            min_mesh_y: 0.0,
            actor_height: 1.9,
            skeleton_span: Some(1.9),
        });
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::Zoning;
        app.world_mut().resource_mut::<ChaseCamera>().snap_to_anchor = true;
        for _ in 0..3 {
            app.update();
        }
        app.world_mut()
            .get_mut::<Transform>(player)
            .unwrap()
            .translation = Vec3::ZERO;
        app.world_mut().resource_mut::<ChaseCamera>().seat_rise = rise;
        for _ in 0..5 {
            app.update();
        }
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
        for _ in 0..90 {
            app.update();
        }
        camera_of(&app, camera).translation
    };
    // Port San d'Oria seabed, eye above the seed: the reference's 2.63 for a seed on the floor,
    // and 2.28, 2.07, 1.99 and 1.98 for seeds 0.5, 1.0, 1.5 and 3.0 over it.
    for (rise, over_seed) in [
        (0.0, 2.63),
        (0.5, 2.28),
        (1.0, 2.07),
        (1.5, 1.99),
        (3.0, 1.98),
    ] {
        let eye = eye_after_zone_in(rise);
        assert!(
            (eye.y - rise - over_seed).abs() < 0.12,
            "rise={rise}: eye={eye:?}"
        );
    }
}

#[test]
fn rendered_free_eye_keeps_distance_slack_with_each_spring_setting() {
    for spring in [false, true] {
        let (mut app, player, camera) = lock_app(spring, Vec3::ZERO, Vec3::Z * 5.0);
        app.update();
        let initial = camera_of(&app, camera).translation;
        let away = -Vec3::new(initial.x, 0.0, initial.z).normalize();
        app.world_mut()
            .get_mut::<Transform>(player)
            .unwrap()
            .translation += away;
        for _ in 0..180 {
            app.update();
        }
        let eye = camera_of(&app, camera).translation;
        assert!(
            eye.distance(initial) < 1e-4,
            "spring={spring}: eye drifted inside band: {initial:?} -> {eye:?}"
        );
    }
}

/// The reference's held tilt key: the eye rises 0.2133 yalm per 30 FPS
/// frame at its standoff, here 3.0 rather than the resting 4.0. Held on past the 6.0 band, it
/// climbs ever slower against the band's pull and closes in, then settles.
#[test]
fn rendered_tilt_lifts_the_eye_at_the_reference_rate_and_keeps_its_standoff() {
    let (mut app, player, camera) = lock_app(false, Vec3::ZERO, Vec3::Z * 5.0);
    app.update();
    let initial = camera_of(&app, camera).translation;
    let toward = Vec3::new(initial.x, 0.0, initial.z).normalize();
    app.world_mut()
        .get_mut::<Transform>(player)
        .unwrap()
        .translation += toward * 1.5;
    for _ in 0..600 {
        app.update();
    }
    let feet = toward * 1.5;
    let horizontal = |eye: Vec3| Vec2::new(eye.x - feet.x, eye.z - feet.z).length();
    let mut last = camera_of(&app, camera).translation;
    assert!((horizontal(last) - 3.0).abs() < 1e-3, "{last:?}");
    let dt = TEST_FRAME.as_secs_f32();
    let mut heights = Vec::new();
    for _ in 0..120 {
        let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
        let step =
            camera_height_pitch_rate_rad_per_sec(1.0, chase.pitch, Some(chase.orbit_radius()));
        chase.pitch = (chase.pitch + step * dt).min(ChaseCamera::PITCH_MAX);
        app.update();
        let eye = camera_of(&app, camera).translation;
        let pivot = feet + Vec3::Y * third_person_anchor_y(None);
        let inside_band = eye.distance(pivot) < ChaseCamera::DIST_MAX;
        assert!(
            horizontal(eye) < 3.0 + 1e-3 && (!inside_band || horizontal(eye) > 3.0 - 1e-3),
            "{eye:?}"
        );
        heights.push(eye.y - last.y);
        last = eye;
    }
    for rise in &heights[..20] {
        assert!(
            (rise - CAMERA_EYE_RISE_YALMS_PER_SEC * dt).abs() < 1e-3,
            "{heights:?}"
        );
    }
    assert!(heights.last().unwrap().abs() < 1e-3, "{heights:?}");
    let pivot = feet + Vec3::Y * third_person_anchor_y(None);
    assert!(
        last.distance(pivot) > ChaseCamera::DIST_MAX + 0.5 && horizontal(last) < 2.9,
        "{last:?} from {pivot:?}"
    );
}

/// The reference's eye held up past the band for 1.8 s and released: height above the feet and
/// horizontal standoff per 30 FPS frame, with its anchor 1.14 above the feet.
#[test]
fn a_tilt_held_past_the_band_climbs_against_its_pull_and_eases_back() {
    const ANCHOR: f32 = 1.14;
    const RELEASE_FRAME: usize = 54;
    const REFERENCE: [(usize, f32, f32); 10] = [
        (24, 5.29, 3.0),
        (30, 6.542, 2.988),
        (36, 7.277, 2.861),
        (42, 7.584, 2.77),
        (48, 7.703, 2.73),
        (54, 7.569, 2.723),
        (60, 6.95, 2.826),
        (66, 6.666, 2.903),
        (72, 6.52, 2.947),
        (78, 6.44, 2.97),
    ];
    let dt = 1.0 / 30.0;
    let focus = Vec3::Y * ANCHOR;
    let mut eye = Vec3::new(0.0, 0.17, 3.0);
    let mut height = None;
    let mut frames = Vec::new();
    for frame in 0..=REFERENCE[REFERENCE.len() - 1].0 {
        let tilted = frame > 0 && frame < RELEASE_FRAME;
        if tilted {
            eye.y += CAMERA_EYE_RISE_YALMS_PER_SEC * dt;
        }
        let (next, held) = follow_free_eye(eye, focus, dt, Vec3::Z, height, tilted, &mut 0.0);
        eye = next;
        height = Some(held);
        frames.push(eye);
    }
    for (frame, up, out) in REFERENCE {
        let at = frames[frame];
        let gap = Vec2::new(at.y - up, Vec2::new(at.x, at.z).length() - out).length();
        assert!(gap < 0.05, "frame {frame}: {at:?} against ({up}, {out})");
    }
}

/// Reference: the eye's tilt held toward the ground for 1.8 s, then released, in
/// 30 FPS frames. The eye stops 0.17 over the ground, closes in along it and springs back out.
#[test]
fn a_tilt_held_past_the_floor_closes_in_along_the_ground_and_springs_back() {
    const ANCHOR: f32 = 1.14;
    const TILT_FRAMES: std::ops::Range<usize> = 6..60;
    const REFERENCE: [(usize, f32, f32); 11] = [
        (0, 6.341, 2.999),
        (20, 3.139, 3.0),
        (34, 0.17, 3.0),
        (35, 0.183, 2.424),
        (40, 0.275, 1.308),
        (50, 0.296, 1.153),
        (59, 0.296, 1.152),
        (60, 0.254, 1.501),
        (61, 0.17, 2.209),
        (66, 0.17, 2.912),
        (75, 0.17, 2.992),
    ];
    let floor = CollisionBvh::from_world_triangles(vec![
        [
            Vec3::new(-50.0, 0.0, -50.0),
            Vec3::new(50.0, 0.0, -50.0),
            Vec3::new(-50.0, 0.0, 50.0),
        ],
        [
            Vec3::new(50.0, 0.0, -50.0),
            Vec3::new(50.0, 0.0, 50.0),
            Vec3::new(-50.0, 0.0, 50.0),
        ],
    ]);
    let dt = 1.0 / 30.0;
    let focus = Vec3::Y * ANCHOR;
    let mut eye = Vec3::new(0.0, 6.341, 2.999);
    let mut height = None;
    let mut trail = EyeTrail::default();
    let mut frames = vec![eye];
    for frame in 1..=REFERENCE[REFERENCE.len() - 1].0 {
        let tilted = TILT_FRAMES.contains(&frame);
        let start = eye;
        if tilted {
            eye.y -= CAMERA_EYE_RISE_YALMS_PER_SEC * dt;
        }
        let (next, held) = follow_free_eye(eye, focus, dt, Vec3::Z, height, tilted, &mut 0.0);
        eye = meet_terrain(start, next, focus, held.holdoff, false, &mut trail, &floor);
        height = Some(EyeHeight {
            gap: (eye.y - focus.y).abs(),
            ..held
        });
        frames.push(eye);
    }
    for (frame, up, out) in REFERENCE {
        let at = frames[frame];
        let gap = Vec2::new(at.y - up, Vec2::new(at.x, at.z).length() - out).length();
        assert!(gap < 0.05, "frame {frame}: {at:?} against ({up}, {out})");
    }
}

/// The reference's idle recovery (FFXiMain 30261006_0, camera loop 0x1001ee60): with four clear
/// look points behind it, an idle eye that loses its line stays put and eases 5% per tick toward
/// the oldest point. A held camera, a short trail, or a count wrapped past 127 snaps the eye to
/// the wall instead.
#[test]
fn an_idle_eye_behind_a_wall_walks_back_along_its_trail() {
    let wall = CollisionBvh::from_world_triangles(vec![
        [
            Vec3::new(-50.0, -50.0, 1.0),
            Vec3::new(50.0, -50.0, 1.0),
            Vec3::new(-50.0, 50.0, 1.0),
        ],
        [
            Vec3::new(50.0, -50.0, 1.0),
            Vec3::new(50.0, 50.0, 1.0),
            Vec3::new(-50.0, 50.0, 1.0),
        ],
    ]);
    let look = Vec3::new(0.0, 1.0, 0.0);
    let eye = Vec3::new(0.0, 1.0, 3.0);
    let mut trail = EyeTrail::default();
    for z in [3.0, 2.9, 2.5, 2.0, 1.5] {
        trail.push(Vec3::new(0.0, 1.0, z));
    }
    assert_eq!(
        trail.count, 4,
        "a point within 0.1 of the newest is not pushed"
    );
    let oldest = trail.points[3];
    assert_eq!(oldest, Vec3::new(0.0, 1.0, 3.0));

    let mut short = EyeTrail { count: 3, ..trail };
    let snapped = meet_terrain(eye, eye, look, 0.0, false, &mut short, &wall);
    assert!(
        (snapped.z - 0.5).abs() < 1e-4 && !short.recovering,
        "{snapped}"
    );
    let mut held = trail;
    let snapped = meet_terrain(eye, eye, look, 5.0, false, &mut held, &wall);
    assert!(
        (snapped.z - 0.5).abs() < 1e-4 && !held.recovering,
        "{snapped}"
    );

    let mut idle = trail;
    let start = Vec3::new(2.0, 1.0, 3.0);
    assert_eq!(
        meet_terrain(start, start, look, 0.0, false, &mut idle, &wall),
        start
    );
    assert!(idle.recovering);
    let next = idle.recover(start, look, 1.0 / 30.0);
    let expected = start + (oldest - start) * (1.0 - 0.95 * 0.95);
    assert!(next.distance(expected) < 1e-4, "{next} against {expected}");
    assert!(idle.recovering);

    let mut wrapped = EyeTrail {
        count: 127,
        ..trail
    };
    wrapped.push(Vec3::new(0.0, 1.0, 1.0));
    assert_eq!(wrapped.count, 128);
    let snapped = meet_terrain(eye, eye, look, 0.0, false, &mut wrapped, &wall);
    assert!(
        (snapped.z - 0.5).abs() < 1e-4 && !wrapped.recovering,
        "a count past 127 reads as negative: {snapped}"
    );

    let mut far = trail;
    far.recovering = true;
    far.recover(start, look + Vec3::X * 20.0, 1.0 / 30.0);
    assert!(
        !far.recovering && far.count == 0,
        "a far look point ends recovery"
    );
}

/// The reference's last free-frame terrain test (FFXiMain 30261006_0, 0x10020a67): a hidden eye,
/// such as one that just armed recovery, is kept 0.2 in front of the wall toward the look point.
#[test]
fn a_hidden_eye_is_held_just_in_front_of_the_wall() {
    let wall = CollisionBvh::from_world_triangles(vec![
        [
            Vec3::new(-50.0, -50.0, 1.0),
            Vec3::new(50.0, -50.0, 1.0),
            Vec3::new(-50.0, 50.0, 1.0),
        ],
        [
            Vec3::new(50.0, -50.0, 1.0),
            Vec3::new(50.0, 50.0, 1.0),
            Vec3::new(-50.0, 50.0, 1.0),
        ],
    ]);
    let look = Vec3::new(0.0, 1.0, 0.0);
    let held = hold_in_front(Vec3::new(0.0, 1.0, 3.0), look, &wall);
    assert!(held.distance(Vec3::new(0.0, 1.0, 0.8)) < 1e-4, "{held}");
    let clear = Vec3::new(0.0, 1.0, 0.5);
    assert_eq!(hold_in_front(clear, look, &wall), clear);
    let past = hold_in_front(Vec3::new(0.0, 1.0, 3.0), Vec3::new(0.0, 1.0, 0.9), &wall);
    assert!(
        past.distance(Vec3::new(0.0, 1.0, 0.8)) < 1e-4,
        "a hit nearer than the standoff carries the eye past the look point: {past}"
    );
}

/// The RID door box `_1b0` on the Cargo Ship (zone 47): FFXI centre (0.345174, -8.694463, -0.5),
/// 2.804 wide, 3.12991 tall and 0.175 thick, unrotated.
fn cargo_ship_door_box() -> ffxi_dat::zone_interaction::ZoneInteraction {
    ffxi_dat::zone_interaction::ZoneInteraction {
        position: [0.345174, -8.694463, -0.5],
        rect_class: 0,
        orientation: [0.0; 3],
        size: [2.804, 3.12991, 0.175],
        source_id: ffxi_dat::datid::DatId(*b"_1b0"),
        dest_id: None,
        param: 0,
        terrain_flags: 0,
        map_id: 0,
        elevator_bottom_y: 0.0,
        elevator_top_y: 0.0,
    }
}

/// An FFXI zone point (y down) in Bevy space, as the zone mesh and RID boxes are placed.
fn from_ffxi(x: f32, y: f32, z: f32) -> Vec3 {
    kuluu_render::scene::mzb_to_bevy(kuluu_snapshot::Vec3 { x, y, z })
}

/// Reference: Cargo Ship at `!pos 0.345 -8.0 -0.5 47`, heading 0 (FFXiMain recomp 4cb22de, motion
/// log of docs/cargo-ship-door-placement-paired-observations-impl-ship-w46-20261205.json). The
/// look point sits inside the closed door box `_1b0`. Frame 1 runs no band ticks and later frames
/// two. The first terrain hit puts the eye 0.5 inside the box's west face. The side test moves it
/// 0.17 beyond the north face, and the last hit leaves it 0.15 from the look point. From then on
/// the band's push and the terrain pull balance 0.01 outside the north face.
#[test]
fn a_closed_door_box_settles_the_eye_just_outside_its_face() {
    // (look FFXI y, reference eye FFXI x, y, z) per 30 FPS frame; the look's x and z stay
    // (0.345, -0.5).
    const FRAMES: [(f32, [f32; 3]); 11] = [
        (-8.5, [-3.655, -10.0, -0.5]),
        (-8.5, [0.2091, -8.551, -0.4625]),
        (-8.6285, [0.3053, -8.6197, -0.4031]),
        (-8.6506, [0.3051, -8.6444, -0.4028]),
        (-8.6244, [0.3051, -8.6284, -0.4026]),
        (-8.5803, [0.3053, -8.5897, -0.4032]),
        (-8.5329, [0.3054, -8.5440, -0.4035]),
        (-8.4889, [0.3054, -8.4997, -0.4034]),
        (-8.4510, [0.3053, -8.4606, -0.4032]),
        (-8.4195, [0.3052, -8.4276, -0.4030]),
        (-8.3940, [0.3052, -8.4007, -0.4028]),
    ];
    // The reference's rest once the look point holds still.
    const SETTLED_LOOK_Y: f32 = -8.3034;
    const SETTLED_EYE: [f32; 3] = [0.3050, -8.3035, -0.4025];
    let tick = 1.0 / super::super::input::RETAIL_MOVE_TICKS_PER_SEC;
    let doors = CameraDoorBoxes::from_closed(vec![cargo_ship_door_box()]);
    let zone = CollisionBvh::from_world_triangles(Vec::new());
    let world = CameraWorld {
        zone: &zone,
        doors: doors.bvh(),
        furniture: &[],
    };
    let mut eye = from_ffxi(FRAMES[0].1[0], FRAMES[0].1[1], FRAMES[0].1[2]);
    let mut height = None;
    let mut trail = EyeTrail::default();
    let mut frame = |eye: &mut Vec3, look_y: f32, ticks: f32| {
        let look = from_ffxi(0.345, look_y, -0.5);
        let start = *eye;
        let (next, held) =
            follow_free_eye(start, look, ticks * tick, Vec3::Z, height, false, &mut 0.0);
        let met = meet_terrain(start, next, look, held.holdoff, false, &mut trail, &world);
        *eye = finish_free_eye(Some(start), met, look, &world);
        height = Some(EyeHeight {
            gap: (eye.y - look.y).abs(),
            ..held
        });
    };
    for (index, &(look_y, [x, y, z])) in FRAMES.iter().enumerate().skip(1) {
        frame(&mut eye, look_y, if index == 1 { 0.0 } else { 2.0 });
        let reference = from_ffxi(x, y, z);
        assert!(
            eye.distance(reference) < 2e-4,
            "frame {index}: {eye} against {reference}"
        );
    }
    for _ in 0..60 {
        frame(&mut eye, SETTLED_LOOK_Y, 2.0);
    }
    let settled = from_ffxi(SETTLED_EYE[0], SETTLED_EYE[1], SETTLED_EYE[2]);
    assert!(eye.distance(settled) < 2e-4, "rest {eye} against {settled}");
}

/// One surface across the side test's span finds the same point from both ends, so the eye stays.
#[test]
fn the_side_test_skips_a_single_surface() {
    let wall = CollisionBvh::from_world_triangles(vec![
        [
            Vec3::new(0.05, -50.0, -50.0),
            Vec3::new(0.05, 50.0, -50.0),
            Vec3::new(0.05, -50.0, 50.0),
        ],
        [
            Vec3::new(0.05, 50.0, -50.0),
            Vec3::new(0.05, 50.0, 50.0),
            Vec3::new(0.05, -50.0, 50.0),
        ],
    ]);
    let eye = Vec3::new(0.0, 1.0, 3.0);
    assert_eq!(clear_sides(eye, Vec3::new(0.0, 1.0, 0.0), &wall), eye);
}

/// The rendered free eye is the one the terrain test leaves, even nearer the look point than the
/// pull-in's minimum distance, and an open door's box no longer holds it.
#[test]
fn a_closed_door_box_holds_the_rendered_eye_and_an_open_one_does_not() {
    let player = from_ffxi(0.345, -7.1634, -0.5);
    let rest = |closed: bool| {
        let (mut app, _me, cam) = lock_app(false, player, player + Vec3::Z * 50.0);
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1.0 / 30.0),
        ))
        .insert_resource(ZoneCollisionBvh(Some(CollisionBvh::from_world_triangles(
            Vec::new(),
        ))))
        .insert_resource(CameraDoorBoxes::from_closed(
            closed.then(cargo_ship_door_box).into_iter().collect(),
        ));
        for _ in 0..120 {
            app.update();
        }
        let look = player + Vec3::Y * third_person_anchor_y(None);
        camera_of(&app, cam).translation.distance(look)
    };
    let closed = rest(true);
    assert!(
        closed < CAMERA_MIN_DISTANCE * 0.5,
        "the closed box holds the eye {closed} from the look point"
    );
    let open = rest(false);
    assert!(
        open > FREE_INNER_DISTANCE - 0.1,
        "with the door open the band carries the eye out to {open}"
    );
}

#[test]
fn focus_follow_matches_recorded_reference_motion_and_settles() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/reference_focus_follow.json")).unwrap();
    let vector = |value: &serde_json::Value| {
        Vec3::new(
            value[0].as_f64().unwrap() as f32,
            0.0,
            value[1].as_f64().unwrap() as f32,
        )
    };
    for scenario in fixture["scenarios"].as_array().unwrap() {
        let samples = scenario["samples"].as_array().unwrap();
        let mut lead = vector(&samples[0]["player"]);
        let mut focus = lead;
        for pair in samples.windows(2) {
            // Reference player state is sampled one Present ahead of its matrix.
            let anchor = vector(&pair[0]["player"]);
            let dt = (pair[1]["t"].as_f64().unwrap() - pair[0]["t"].as_f64().unwrap()) as f32;
            (lead, focus) = follow_focus(lead, focus, anchor, dt);
            let expected = vector(&pair[1]["focus"]);
            assert!(
                focus.distance(expected) < 0.03,
                "{} t={}: actual={focus:?}, reference={expected:?}",
                scenario["name"],
                pair[1]["t"]
            );
        }
        let anchor = vector(&samples.last().unwrap()["player"]);
        for _ in 0..180 {
            (lead, focus) = follow_focus(lead, focus, anchor, 1.0 / 60.0);
        }
        assert!(focus.distance(anchor) < 0.0001);
    }
}

#[test]
fn focus_height_matches_reference_curb_motion() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/reference_focus_height.json")).unwrap();
    let anchor = |row: &serde_json::Value| {
        Vec3::new(
            row["anchor"][0].as_f64().unwrap() as f32,
            row["anchor"][1].as_f64().unwrap() as f32,
            row["anchor"][2].as_f64().unwrap() as f32,
        )
    };
    for scenario in fixture["scenarios"].as_array().unwrap() {
        let rows = scenario["samples"].as_array().unwrap();
        let mut lead = anchor(&rows[0]);
        let mut focus = lead;
        for pair in rows.windows(2) {
            let dt = (pair[1]["t"].as_f64().unwrap() - pair[0]["t"].as_f64().unwrap()) as f32;
            (lead, focus) = follow_focus(lead, focus, anchor(&pair[0]), dt);
            let expected = pair[1]["focus_height"].as_f64().unwrap() as f32;
            assert!(
                (focus.y - expected).abs() < 0.03,
                "{} t={}: height={}, reference={expected}",
                scenario["name"],
                pair[1]["t"],
                focus.y
            );
        }
        assert!((focus.y - anchor(rows.last().unwrap()).y).abs() < 0.0001);
    }
}

#[test]
fn rendered_focus_eases_a_height_step_and_then_settles() {
    let (mut app, player, camera) = lock_app(false, Vec3::ZERO, Vec3::Z * 5.0);
    for _ in 0..3 {
        app.update();
    }
    let initial = camera_of(&app, camera).translation.y;
    app.world_mut()
        .get_mut::<Transform>(player)
        .unwrap()
        .translation
        .y = 0.3;
    app.update();
    let first_step = camera_of(&app, camera).translation.y - initial;
    assert!(
        first_step > 0.0 && first_step < 0.02,
        "camera passed through a 0.3-yalm height step: {first_step}"
    );
    for _ in 0..180 {
        app.update();
    }
    let settled = camera_of(&app, camera).translation.y - initial;
    assert!((settled - 0.3).abs() < 0.0001);
}

#[test]
fn camera_distance_never_collapses_into_the_anchor() {
    // XIM PolarCamera.kt getAdjustedRadiusFromCollision collisionDistance: (distance - 0.25).coerceAtLeast(0.5) — a wall
    // right at the anchor (tiny Mog House rooms) must not pull the camera
    // inside the character model.
    assert_eq!(clamped_camera_distance(0.0, 6.0), CAMERA_MIN_DISTANCE);
    assert_eq!(clamped_camera_distance(0.3, 6.0), CAMERA_MIN_DISTANCE);
}

#[test]
fn collision_sweeps_the_distance_the_camera_actually_travels() {
    let chase = ChaseCamera {
        distance: ChaseCamera::DIST_MIN,
        pitch: ChaseCamera::PITCH_MAX,
        ..Default::default()
    };
    assert!(
        chase.orbit_radius() > chase.distance + 0.5,
        "a pitched close camera swings out well past chase.distance \
         ({} vs {}) — sweeping chase.distance here would leave the far end \
         of the eye's travel unswept, which is how it left the building",
        chase.orbit_radius(),
        chase.distance
    );
}

#[test]
fn camera_distance_pads_off_walls_and_caps_at_wanted() {
    assert_eq!(clamped_camera_distance(3.0, 6.0), 3.0 - WALL_PAD);
    assert_eq!(clamped_camera_distance(100.0, 6.0), 6.0);
    assert_eq!(
        clamped_camera_distance(6.0, 6.0),
        6.0,
        "an unobstructed eye keeps its full distance"
    );
}

#[test]
fn mog_house_camera_always_collides_with_mmb_furniture() {
    // The MH exit door is a zone MMB static placement, not MZB wall geometry;
    // with the default Mzb source the camera would slip through the doorway
    // gap. Inside a Mog House, MMB collision must be on regardless of source.
    assert!(camera_collides_with_mmb(CameraCollisionSource::Mzb, true));
    assert!(!camera_collides_with_mmb(CameraCollisionSource::Mzb, false));
    assert!(camera_collides_with_mmb(CameraCollisionSource::Mmb, false));
    assert!(camera_collides_with_mmb(CameraCollisionSource::Both, false));
}

/// Zone-in snap must land on frame one — no lerp from wherever the last
/// zone left the eye. The focus rises from the feet: two ticks in, it has
/// covered 1 - 0.75^2 of the anchor's rise. The empty zone BVH is
/// resolve_camera's hard requirement: it raycasts the boom against zone MZB.
#[test]
fn snap_to_anchor_places_eye_behind_player_without_smoothing() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f32(
                2.0 / super::super::input::RETAIL_MOVE_TICKS_PER_SEC,
            ),
        ))
        .insert_resource(CameraMode::Chase)
        .insert_resource(kuluu_render::GraphicsSettings {
            camera_spring: false,
            ..Default::default()
        })
        .insert_resource(SceneState::default())
        .init_resource::<ZoneCollisionBvh>()
        .insert_resource(kuluu_render::camera::CameraStepSmoothing::default())
        .init_resource::<kuluu_render::cutscene::CutsceneMode>()
        .init_resource::<kuluu_render::lock_on::LockOn>()
        .init_resource::<kuluu_render::ViewFov>()
        .insert_resource(ChaseCamera {
            snap_to_anchor: true,
            ..Default::default()
        })
        .add_systems(Update, resolve_camera);

    // A first update starts the clock, so the snap frame has its two ticks.
    app.update();
    let player_pos = Vec3::new(10.0, 1.0, -4.0);
    app.world_mut()
        .spawn((IsSelf, Transform::from_translation(player_pos)));
    let cam = app
        .world_mut()
        .spawn((OperatorCamera, Transform::from_xyz(999.0, 500.0, -999.0)))
        .id();

    app.update();

    let chase = app.world().resource::<ChaseCamera>();
    assert!(!chase.snap_to_anchor, "snap flag consumed by the update");
    let expected_yaw = yaw_for_heading(
        app.world()
            .resource::<SceneState>()
            .snapshot
            .self_pos
            .heading,
    );
    assert_eq!(
        chase.yaw, expected_yaw,
        "zone-in yaw follows player heading"
    );

    let anchor = player_pos + Vec3::Y * third_person_anchor_y(None) * (1.0 - 0.75 * 0.75);
    let expected_dist = chase.orbit_radius();
    let cos_p = chase.pitch.cos();
    let sin_p = chase.pitch.sin();
    let dir = Vec3::new(
        expected_yaw.sin() * cos_p,
        sin_p,
        expected_yaw.cos() * cos_p,
    );
    let expected_eye = anchor + dir * expected_dist;
    let cam_t = *app.world().get::<Transform>(cam).unwrap();
    assert!(
        (cam_t.translation - expected_eye).length() < 1e-4,
        "eye {:?} snapped to {expected_eye:?} behind the player, no lerp from the old zone",
        cam_t.translation
    );
    let look = *cam_t.forward();
    let want = (anchor - expected_eye).normalize();
    assert!(
        (look - want).length() < 1e-4,
        "camera faces along the player's heading: {look:?} != {want:?}"
    );
}

#[test]
fn a_seated_pose_reads_back_its_pitch_after_a_large_jump() {
    let player = Vec3::new(10.0, 1.0, -4.0);
    let (mut app, _, _) = lock_app(false, player, Vec3::ZERO);
    app.update();
    for pitch in [0.6, 0.15, -0.2] {
        let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
        chase.pitch = pitch;
        chase.seat_pose = true;
        app.update();
        let chase = app.world().resource::<ChaseCamera>();
        assert!(!chase.seat_pose, "the update consumes the request");
        assert!(
            (chase.pitch - pitch).abs() < 1e-4,
            "asked {pitch}, read {}",
            chase.pitch
        );
    }
}

/// The camera's angle round from behind the player after `frames` 30 FPS frames. The player
/// starts with the camera behind. The body turns `turn` radians and the camera input turns the
/// camera `camera_turn` radians. If `step` is set, the player moves one walk frame along its new
/// facing before standing still.
fn swing_trial(
    view: CameraView,
    turn: f32,
    camera_turn: f32,
    step: bool,
    frames: usize,
) -> Vec<f32> {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1.0 / 30.0),
        ))
        .insert_resource(CameraMode::Chase)
        .insert_resource(view)
        .insert_resource(kuluu_render::GraphicsSettings {
            camera_spring: false,
            ..Default::default()
        })
        .insert_resource(SceneState::default())
        .init_resource::<ZoneCollisionBvh>()
        .insert_resource(kuluu_render::camera::CameraStepSmoothing::default())
        .init_resource::<kuluu_render::cutscene::CutsceneMode>()
        .init_resource::<kuluu_render::lock_on::LockOn>()
        .init_resource::<kuluu_render::ViewFov>()
        .insert_resource(ChaseCamera {
            snap_to_anchor: true,
            ..Default::default()
        })
        .add_systems(Update, resolve_camera);
    app.update();
    let player = app
        .world_mut()
        .spawn((IsSelf, Transform::from_xyz(10.0, 1.0, -4.0)))
        .id();
    app.world_mut()
        .spawn((OperatorCamera, Transform::default()));
    // Heading 0 faces +x, and its zone-in camera sits behind on -x.
    app.update();
    app.world_mut().resource_mut::<ChaseCamera>().yaw += camera_turn;
    {
        let mut t = app.world_mut().get_mut::<Transform>(player).unwrap();
        t.rotation = Quat::from_rotation_y(-turn);
        if step {
            t.translation += Vec3::new(turn.cos(), 0.0, turn.sin()) * 0.17;
        }
    }
    let behind = -turn - std::f32::consts::FRAC_PI_2;
    (0..frames)
        .map(|_| {
            app.update();
            continuous_yaw(0.0, app.world().resource::<ChaseCamera>().yaw - behind)
        })
        .collect()
}

#[test]
fn chase_cam_swings_behind_a_turned_body_and_stops_at_its_window_edge() {
    for step in [false, true] {
        let rels = swing_trial(CameraView::ChaseCam, 0.8, 0.0, step, 60);
        let last = *rels.last().unwrap();
        assert!(
            (0.135..0.1416).contains(&last),
            "step {step}: final rel {last}"
        );
        assert!(rels.windows(2).all(|w| w[1] <= w[0] + 1e-4), "{rels:?}");
    }
}

/// The camera input holds the swing off until the player leaves the spot.
#[test]
fn chase_cam_holds_an_offset_after_a_camera_turn_while_the_player_stands() {
    let rels = swing_trial(CameraView::ChaseCam, 0.0, 0.8, false, 30);
    assert!(rels.iter().all(|r| (r - 0.8).abs() < 1e-4), "{rels:?}");
}

#[test]
fn normal_view_never_swings() {
    let rels = swing_trial(CameraView::Normal, 0.8, 0.0, true, 60);
    let last = *rels.last().unwrap();
    assert!((last - 0.8).abs() < 0.05, "Normal drifted to {last}");
}

#[test]
fn chase_cam_leaves_a_camera_the_player_faces() {
    // Turned to face the camera, as the reference's backward walk left it at rel -3.07.
    let rels = swing_trial(CameraView::ChaseCam, 2.6, 0.0, true, 40);
    let last = *rels.last().unwrap();
    assert!((last - 2.6).abs() < 0.05, "facing camera swung to {last}");
}

/// At full down-tilt the eye never drops a full EYE_FLOOR_BELOW_PIVOT
/// under the pivot: a forced-down camera views the floor from above it,
/// not from below it.
#[test]
fn full_down_tilt_keeps_the_eye_above_the_floor() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(CameraMode::Chase)
        .insert_resource(kuluu_render::GraphicsSettings {
            camera_spring: false,
            ..Default::default()
        })
        .insert_resource(SceneState::default())
        .init_resource::<ZoneCollisionBvh>()
        .insert_resource(kuluu_render::camera::CameraStepSmoothing::default())
        .init_resource::<kuluu_render::cutscene::CutsceneMode>()
        .init_resource::<kuluu_render::lock_on::LockOn>()
        .init_resource::<kuluu_render::ViewFov>()
        .insert_resource(ChaseCamera {
            pitch: ChaseCamera::PITCH_MIN,
            ..Default::default()
        })
        .add_systems(Update, resolve_camera);

    let player_pos = Vec3::new(0.0, 1.0, 0.0);
    app.world_mut()
        .spawn((IsSelf, Transform::from_translation(player_pos)));
    let cam = app
        .world_mut()
        .spawn((OperatorCamera, Transform::from_xyz(0.0, 0.0, 0.0)))
        .id();

    app.update();

    let cam_t = *app.world().get::<Transform>(cam).unwrap();
    let pivot_y = player_pos.y + third_person_anchor_y(None);
    let below = pivot_y - cam_t.translation.y;
    assert!(
        below <= EYE_FLOOR_BELOW_PIVOT + 1e-5,
        "eye {below} yalms under the pivot at full down-tilt"
    );
    assert!(below > 0.0, "a full down-tilt must still look down");
}

/// While a running event holds the camera, the chase writes nothing: the
/// scripted view (frozen or routed by the cutscene camera task) is not
/// pulled back behind the player on every frame.
#[test]
fn cutscene_camera_lock_holds_the_chase_off_the_camera() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(CameraMode::Chase)
        .insert_resource(kuluu_render::GraphicsSettings::default())
        .insert_resource(SceneState::default())
        .init_resource::<ZoneCollisionBvh>()
        .insert_resource(kuluu_render::camera::CameraStepSmoothing::default())
        .insert_resource(kuluu_render::cutscene::CutsceneMode::active_locked())
        .init_resource::<kuluu_render::lock_on::LockOn>()
        .init_resource::<kuluu_render::ViewFov>()
        .insert_resource(ChaseCamera::default())
        .add_systems(Update, resolve_camera);

    let player_pos = Vec3::new(10.0, 1.0, -4.0);
    app.world_mut()
        .spawn((IsSelf, Transform::from_translation(player_pos)));
    let cam = app
        .world_mut()
        .spawn((OperatorCamera, Transform::from_xyz(999.0, 500.0, -999.0)))
        .id();

    for _ in 0..5 {
        app.update();
    }
    let cam_t = *app.world().get::<Transform>(cam).unwrap();
    assert_eq!(
        cam_t.translation,
        Vec3::new(999.0, 500.0, -999.0),
        "the event-held camera must not be touched by the chase"
    );
}

/// Inside the dead zone the focus does not move: a pivot wobbling 5 cm
/// every frame never reaches the camera. This is the jitter the old
/// follow passed straight through.
#[test]
fn focus_deadzone_swallows_pivot_wobble() {
    const DEAD_ZONE: f32 = 0.5;
    let mut focus = Vec2::new(10.0, -4.0);
    let start = focus;
    for i in 0..600 {
        let wobble = Vec2::new(
            if i % 2 == 0 { 0.05 } else { -0.05 },
            if i % 3 == 0 { 0.04 } else { -0.03 },
        );
        focus = leash(focus, start + wobble, 0.0, DEAD_ZONE, Vec2::ZERO);
        assert_eq!(focus, start, "frame {i}: the focus moved");
    }
}

/// Inside the slack band the eye does not move, and so the yaw does not
/// either; outside it the eye is dragged to the band's edge in one step.
#[test]
fn eye_holds_inside_the_band_and_clamps_outside_it() {
    let focus = Vec2::ZERO;
    let fb = Vec2::Y;
    let e = Vec2::new(0.0, 4.5);
    assert_eq!(leash(e, focus, 3.0, 6.0, fb), e);
    let far = leash(Vec2::new(0.0, 9.0), focus, 3.0, 6.0, fb);
    assert!((far.length() - 6.0).abs() < 1e-5);
    let near = leash(Vec2::new(0.0, 1.0), focus, 3.0, 6.0, fb);
    assert!((near.length() - 3.0).abs() < 1e-5);
}

/// Held D against this camera: the player runs camera-right every step.
/// The yaw turns one way only, by at most the step over the band's inner
/// edge per step. It never spins, and it never reverses.
#[test]
fn held_d_turns_the_leash_one_way_without_spinning() {
    const MAX: f32 = 6.0;
    const MIN: f32 = 3.0;
    const STEP: f32 = 0.1;
    const DEAD_ZONE: f32 = 0.5;
    let fb = Vec2::Y;
    let mut yaw = 0.0_f32;
    let mut focus = Vec2::ZERO;
    let mut eye = focus + Vec2::new(yaw.sin(), yaw.cos()) * MAX;
    let mut pivot = focus;
    let mut first_sign = 0.0_f32;
    for i in 0..600 {
        // Camera forward is -(sin yaw, cos yaw) in bevy xz; right of a
        // forward (fx, fz) with Y up is (-fz, fx), here (cos yaw, -sin yaw).
        pivot += Vec2::new(yaw.cos(), -yaw.sin()) * STEP;
        focus = leash(focus, pivot, 0.0, DEAD_ZONE, Vec2::ZERO);
        eye = leash(eye, focus, MIN, MAX, fb);
        let v = eye - focus;
        let next = continuous_yaw(yaw, v.x.atan2(v.y));
        let d = next - yaw;
        assert!(
            d.abs() <= (STEP / MIN).atan() * 1.05,
            "step {i}: yaw jumped {d}"
        );
        if d != 0.0 {
            if first_sign == 0.0 {
                first_sign = d.signum();
            } else {
                assert_eq!(d.signum(), first_sign, "step {i}: the turn reversed");
            }
        }
        yaw = next;
    }
    assert!(first_sign != 0.0, "a held D must turn the camera");
}

/// Running straight away drags the eye straight behind: no turn.
#[test]
fn leash_run_away_keeps_the_yaw() {
    const DEAD_ZONE: f32 = 0.5;
    let yaw = 0.7_f32;
    let away = -Vec2::new(yaw.sin(), yaw.cos());
    let fb = Vec2::new(yaw.sin(), yaw.cos());
    let mut focus = Vec2::ZERO;
    let mut eye = focus + fb * 6.0;
    let mut pivot = focus;
    for _ in 0..300 {
        pivot += away * 0.1;
        focus = leash(focus, pivot, 0.0, DEAD_ZONE, Vec2::ZERO);
        eye = leash(eye, focus, 3.0, 6.0, fb);
    }
    let v = eye - focus;
    assert!((v.x.atan2(v.y) - yaw).abs() < 1e-4);
}

/// Same-zone reentry: a session that ended with a short eased boom (spring pulled in, or a
/// Q/E catch still running) must not hand that history to the next session's fresh camera.
#[test]
fn same_zone_camera_respawn_discards_old_resolver_state() {
    use crate::view_native::{input, AppPhase};
    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;
    use kuluu_render::camera::{reset_camera_follow, spawn_camera, AnchorFollow};
    use kuluu_render::components::{InGameEntity, WorldEntity};
    const ZONE: u16 = 100;
    const TARGET_ID: u32 = 77;
    const TICK_HZ: f64 = 60.0;
    const EPSILON: f32 = 0.0001;
    const MANUAL_STEP: f32 = 0.04;
    const SHORT_HOLD: usize = 90;
    const LEASH_YALMS: f32 = 1.0;
    const LAUNCHER_HOLD: usize = 10;
    const SETTLE_FRAMES: usize = 60;
    const TURN_FRAMES: usize = 30;
    for spring in [false, true] {
        for lock_history in [false, true] {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, StatesPlugin))
                .insert_resource(TimeUpdateStrategy::ManualDuration(
                    std::time::Duration::from_secs_f64(1.0 / TICK_HZ),
                ))
                .init_state::<AppPhase>()
                .insert_resource(kuluu_render::GraphicsSettings {
                    camera_spring: spring,
                    camera_leash_yalms: LEASH_YALMS,
                    volumetric_fog: false,
                    ..default()
                })
                .insert_resource(CameraMode::Chase)
                .init_resource::<SceneState>()
                .init_resource::<ZoneCollisionBvh>()
                .init_resource::<AnchorFollow>()
                .init_resource::<kuluu_render::camera::CameraStepSmoothing>()
                .init_resource::<kuluu_render::cutscene::CutsceneMode>()
                .init_resource::<kuluu_render::lock_on::LockOn>()
                .init_resource::<kuluu_render::Target>()
                .init_resource::<kuluu_render::ViewFov>()
                .init_resource::<kuluu_render::combat_stance::RestStance>()
                .init_resource::<input::AutoRun>()
                .add_systems(OnEnter(AppPhase::InGame), spawn_camera)
                .add_systems(
                    OnExit(AppPhase::InGame),
                    (
                        |mut commands: Commands,
                         entities: Query<Entity, With<InGameEntity>>,
                         mut scene: ResMut<SceneState>,
                         mut bvh: ResMut<ZoneCollisionBvh>| {
                            for entity in &entities {
                                commands.entity(entity).try_despawn();
                            }
                            *scene = SceneState::default();
                            *bvh = ZoneCollisionBvh::default();
                        },
                        reset_camera_follow,
                    )
                        .chain(),
                )
                .add_systems(
                    Update,
                    (
                        input::reset_interaction_flags_on_zone_change,
                        resolve_camera,
                    )
                        .chain()
                        .run_if(in_state(AppPhase::InGame)),
                );
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .zone_id = Some(ZONE);
            app.world_mut()
                .spawn((InGameEntity, IsSelf, Transform::default()));
            app.world_mut().spawn((
                InGameEntity,
                WorldEntity {
                    id: TARGET_ID,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Mob,
                },
                Transform::from_xyz(3.0, 0.0, 4.0),
            ));
            app.world_mut()
                .resource_mut::<NextState<AppPhase>>()
                .set(AppPhase::InGame);
            app.update();
            let mut camera_query = app
                .world_mut()
                .query_filtered::<(Entity, &Transform), With<OperatorCamera>>();
            let (old_camera, transform) = camera_query.single(app.world()).unwrap();
            let initial_eye = transform.translation;
            app.world_mut().resource_mut::<ChaseCamera>().distance = ChaseCamera::DIST_MIN;
            for _ in 0..SHORT_HOLD {
                app.update();
            }
            for _ in 0..TURN_FRAMES {
                app.world_mut().resource_mut::<ChaseCamera>().yaw += MANUAL_STEP;
                app.update();
            }
            if lock_history {
                app.world_mut()
                    .resource_mut::<kuluu_render::lock_on::LockOn>()
                    .target_id = Some(TARGET_ID);
                for _ in 0..TURN_FRAMES {
                    app.update();
                }
                app.world_mut()
                    .resource_mut::<kuluu_render::lock_on::LockOn>()
                    .target_id = None;
                for _ in 0..LAUNCHER_HOLD {
                    app.update();
                }
            }
            app.world_mut()
                .resource_mut::<NextState<AppPhase>>()
                .set(AppPhase::Launcher);
            app.update();
            assert!(app.world().get_entity(old_camera).is_err());
            for _ in 0..LAUNCHER_HOLD {
                app.update();
            }
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .zone_id = Some(ZONE);
            app.world_mut()
                .spawn((InGameEntity, IsSelf, Transform::default()));
            app.world_mut()
                .resource_mut::<NextState<AppPhase>>()
                .set(AppPhase::InGame);
            app.update();
            let (new_camera, transform) = camera_query.single(app.world()).unwrap();
            assert_ne!(new_camera, old_camera);
            assert!((transform.translation - initial_eye).length() < EPSILON,
                "spring={spring}, lock_history={lock_history}, initial={initial_eye:?}, reentry={:?}", transform.translation);
            for _ in 0..SETTLE_FRAMES {
                app.update();
            }
            let (_, transform) = camera_query.single(app.world()).unwrap();
            assert!((transform.translation - initial_eye).length() < EPSILON);
        }
    }
}

/// A manual yaw request must move the camera by the requested amount under every
/// `camera_spring` setting and then hold: a spring setting gates boom-distance easing,
/// not the bearing (unverified lead, untracked note 2026-10-07-camera-orbit-channels.md).
#[test]
fn manual_orbit_preserves_direction_with_each_spring_setting() {
    const YAW_STEP: f32 = 0.1;
    const EPSILON: f32 = 0.0001;
    const TICK_HZ: f32 = 60.0;
    for spring in [false, true] {
        for step in [-YAW_STEP, YAW_STEP] {
            let mut app = App::new();
            app.init_resource::<Time>()
                .insert_resource(CameraMode::Chase)
                .insert_resource(kuluu_render::GraphicsSettings {
                    camera_spring: spring,
                    ..default()
                })
                .init_resource::<SceneState>()
                .init_resource::<ZoneCollisionBvh>()
                .init_resource::<kuluu_render::camera::CameraStepSmoothing>()
                .init_resource::<kuluu_render::cutscene::CutsceneMode>()
                .init_resource::<kuluu_render::lock_on::LockOn>()
                .init_resource::<kuluu_render::ViewFov>()
                .insert_resource(ChaseCamera {
                    yaw: 0.0,
                    synced_initial: true,
                    snap_to_anchor: true,
                    ..default()
                })
                .add_systems(Update, resolve_camera);
            app.world_mut().spawn((IsSelf, Transform::default()));
            let camera = app
                .world_mut()
                .spawn((OperatorCamera, Transform::default()))
                .id();
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / TICK_HZ));
            // The snapped focus rises from the feet before the camera holds.
            for _ in 0..60 {
                app.world_mut().run_schedule(Update);
            }
            let initial_yaw = app.world().resource::<ChaseCamera>().yaw;
            app.world_mut().resource_mut::<ChaseCamera>().yaw += step;
            app.world_mut().run_schedule(Update);
            let actual = app.world().resource::<ChaseCamera>().yaw - initial_yaw;
            assert!(
                (actual - step).abs() < EPSILON,
                "spring={spring}, requested={step}, actual={actual}"
            );
            let eye = app.world().get::<Transform>(camera).unwrap().translation;
            for _ in 0..10 {
                app.world_mut().run_schedule(Update);
            }
            assert!(
                (app.world().resource::<ChaseCamera>().yaw - initial_yaw - step).abs() < EPSILON
            );
            assert!(
                (app.world().get::<Transform>(camera).unwrap().translation - eye).length()
                    < EPSILON
            );
        }
    }
}

/// The server can place the player after the self actor appears; the eye
/// must start behind the placed heading.
#[test]
fn the_initial_yaw_follows_the_heading_until_zone_entry() {
    let mut app = App::new();
    app.init_resource::<Time>()
        .insert_resource(CameraMode::Chase)
        .init_resource::<kuluu_render::GraphicsSettings>()
        .init_resource::<SceneState>()
        .init_resource::<ZoneCollisionBvh>()
        .init_resource::<kuluu_render::camera::CameraStepSmoothing>()
        .init_resource::<kuluu_render::cutscene::CutsceneMode>()
        .init_resource::<kuluu_render::lock_on::LockOn>()
        .init_resource::<kuluu_render::ViewFov>()
        .init_resource::<ChaseCamera>()
        .add_systems(Update, resolve_camera);
    app.world_mut().spawn((IsSelf, Transform::default()));
    app.world_mut()
        .spawn((OperatorCamera, Transform::default()));
    let enter = |app: &mut App, heading: u8, stage| {
        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.snapshot.self_pos.heading = heading;
        state.snapshot.stage = stage;
        app.world_mut().run_schedule(Update);
        app.world().resource::<ChaseCamera>().yaw
    };
    use kuluu_snapshot::Stage;
    let near = |yaw: f32, heading: u8| (yaw - yaw_for_heading(heading)).abs() < 1e-4;
    assert!(near(enter(&mut app, 0, Stage::Zoning), 0));
    assert!(near(enter(&mut app, 192, Stage::InZone), 192));
    assert!(
        near(enter(&mut app, 64, Stage::InZone), 192),
        "a later heading leaves the eye alone"
    );
}

/// The behind-the-target case: a wide gap turns at the constant max rate,
/// not the exponential's small first step.
#[test]
fn catch_step_uses_the_max_rate_from_a_wide_gap() {
    let want = 0.4;
    let yaw = want + std::f32::consts::FRAC_PI_2;
    let got = yaw + catch_step(want - yaw, 1.0 / 60.0);
    let expected = want + std::f32::consts::FRAC_PI_2
        - super::super::input::LOCK_CAM_MAX_TURN_RAD_PER_SEC / 60.0;
    assert!(
        (got - expected).abs() < 1e-5,
        "wide gap turns at the max rate, got {got} want {expected}"
    );
}

#[test]
fn catch_step_lands_exactly_with_a_long_tick() {
    let want = 0.4;
    let got = want + 0.5 + catch_step(-0.5, 1.0);
    assert!(
        (continuous_yaw(want, got) - want).abs() < 1e-5,
        "a tick longer than the gap must land on the bearing, not overshoot"
    );
}

#[test]
fn catch_step_settles_through_the_exponential_inside_the_arrival_gap() {
    let want = 0.4;
    let gap = super::super::input::LOCK_CAM_ARRIVAL_GAP_RAD * 0.5;
    let got = want + gap + catch_step(-gap, 1.0 / 60.0);
    let remaining = gap * (-(LOCK_TURN_RATE / 60.0)).exp();
    assert!(
        (continuous_yaw(want, got) - want - remaining).abs() < 1e-5,
        "inside the arrival gap the exponential settles in"
    );
}

/// The rig turns rigidly about the player: the focus keeps its offset
/// from the player, the eye keeps its distance from the focus, and the
/// eye-to-focus direction lands on the new yaw.
#[test]
fn a_manual_turn_rotates_the_rig_about_the_player() {
    let player = Vec2::new(10.0, -3.0);
    let focus = player + Vec2::new(0.4, 0.1);
    let yaw0 = 0.3_f32;
    let eye = focus + Vec2::new(yaw0.sin(), yaw0.cos()) * 5.0;
    for d in [0.05_f32, 0.5, -1.2, 3.0] {
        let f = rotate_about(focus, player, d);
        let e = rotate_about(eye, player, d);
        assert!(((f - player).length() - (focus - player).length()).abs() < 1e-5);
        assert!(((e - f).length() - 5.0).abs() < 1e-4);
        let v = e - f;
        let got = v.x.atan2(v.y);
        let want = yaw0 + d;
        let diff = (got - want + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        assert!(
            diff.abs() < 1e-4,
            "turn {d}: eye-to-focus yaw {got}, want {want}"
        );
    }
}

/// Many small turns add up to one big one: holding an arrow key does not
/// drift the rig off the player.
#[test]
fn held_turn_does_not_drift_off_the_player() {
    let player = Vec2::new(0.0, 0.0);
    let mut focus = player + Vec2::new(0.45, 0.0);
    let r0 = (focus - player).length();
    for _ in 0..720 {
        focus = rotate_about(focus, player, std::f32::consts::TAU / 720.0);
    }
    assert!(((focus - player).length() - r0).abs() < 1e-3);
    assert!((focus - (player + Vec2::new(0.45, 0.0))).length() < 1e-2);
}

/// One 60 Hz frame per update, so the lock tests step the same time on any machine.
const TEST_FRAME: std::time::Duration = std::time::Duration::from_micros(16_667);

/// A chase app with the camera, the player at `player` and a mob (world id 7) at `target`.
fn lock_app(camera_spring: bool, player: Vec3, target: Vec3) -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(TEST_FRAME))
        .insert_resource(CameraMode::Chase)
        .insert_resource(kuluu_render::GraphicsSettings {
            camera_spring,
            ..Default::default()
        })
        .insert_resource(SceneState::default())
        .init_resource::<ZoneCollisionBvh>()
        .insert_resource(kuluu_render::camera::CameraStepSmoothing::default())
        .init_resource::<kuluu_render::cutscene::CutsceneMode>()
        .insert_resource(kuluu_render::lock_on::LockOn::default())
        .init_resource::<kuluu_render::ViewFov>()
        .insert_resource(ChaseCamera::default())
        .add_systems(Update, resolve_camera);
    let me = app
        .world_mut()
        .spawn((IsSelf, Transform::from_translation(player)))
        .id();
    let cam = app
        .world_mut()
        .spawn((OperatorCamera, Transform::from_translation(Vec3::ZERO)))
        .id();
    app.world_mut().spawn((
        kuluu_render::components::WorldEntity {
            id: 7,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Mob,
        },
        Transform::from_translation(target),
    ));
    (app, me, cam)
}

fn lock(app: &mut App, on: bool) {
    app.world_mut()
        .resource_mut::<kuluu_render::lock_on::LockOn>()
        .target_id = on.then_some(7);
}

fn camera_of(app: &App, cam: Entity) -> Transform {
    *app.world().entity(cam).get::<Transform>().unwrap()
}

/// How far off the line from the target through the player the camera looks back at itself.
fn angle_off_the_line(cam: &Transform, player: Vec3, target: Vec3) -> f32 {
    (-*cam.forward()).angle_between(player - target)
}

/// H with the target off to the side of the free camera: the first locked frame turns the eye in to
/// about the lock cone's edge, on the side it was already on, and it stays off the line on that side
/// once the look point has slid to the midpoint. Without a model the camera points fall back to the
/// anchor height on both actors.
#[test]
fn a_lock_turns_the_eye_in_to_the_cone_on_its_own_side() {
    let player = Vec3::new(0.0, 1.0, 0.0);
    let (mut app, _me, cam) = lock_app(false, player, Vec3::new(0.0, 1.0, 50.0));
    for _ in 0..10 {
        app.update();
    }
    // Put the target square to the camera's side: the free eye sits a quarter turn off the line.
    let eye = camera_of(&app, cam).translation;
    let back = Vec3::new(eye.x - player.x, 0.0, eye.z - player.z).normalize();
    let target = player + Vec3::new(back.z, 0.0, -back.x) * 5.0;
    let mut q = app
        .world_mut()
        .query_filtered::<&mut Transform, With<kuluu_render::components::WorldEntity>>();
    for mut t in q.iter_mut(app.world_mut()) {
        t.translation = target;
    }
    let half = super::super::locked_camera::lock_frame(
        (player - target).length(),
        kuluu_render::graphics_settings::RETAIL_DEFAULT_FOCAL_LENGTH,
    )
    .half_angle;
    let start = angle_off_the_line(&camera_of(&app, cam), player, target);
    lock(&mut app, true);
    app.update();
    let first = angle_off_the_line(&camera_of(&app, cam), player, target);
    assert!(
        first < half + 0.1 && start > half + 0.5,
        "the first locked frame turns the eye in to the cone: {} deg from {} deg against {} deg",
        first.to_degrees(),
        start.to_degrees(),
        half.to_degrees()
    );
    for _ in 0..240 {
        app.update();
    }
    let view = camera_of(&app, cam);
    let off = angle_off_the_line(&view, player, target);
    assert!(
        off > half * 0.5 && off <= half + 1e-3,
        "settled off the line inside the cone: {} deg against {} deg",
        off.to_degrees(),
        half.to_degrees()
    );
    assert!(
        (view.translation - player).dot(back) > 0.0,
        "on the side the camera started on, not swung through the target"
    );
}

/// H with the free camera square behind the player and the target straight ahead, a hair to the
/// camera's left: the eye starts inside the lock cone, so the lock leaves it behind the player
/// instead of swinging it out to the cone's edge.
#[test]
fn a_lock_from_behind_stays_behind_the_player() {
    let player = Vec3::new(0.0, 1.0, 0.0);
    let (mut app, _me, cam) = lock_app(false, player, Vec3::new(0.0, 1.0, 50.0));
    for _ in 0..10 {
        app.update();
    }
    let eye = camera_of(&app, cam).translation;
    let back = Vec3::new(eye.x - player.x, 0.0, eye.z - player.z).normalize();
    let left = Vec3::new(-back.z, 0.0, back.x);
    let target = player - back * 5.0 + left * 0.1;
    let mut q = app
        .world_mut()
        .query_filtered::<&mut Transform, With<kuluu_render::components::WorldEntity>>();
    for mut t in q.iter_mut(app.world_mut()) {
        t.translation = target;
    }
    let half = super::super::locked_camera::lock_frame(
        (player - target).length(),
        kuluu_render::graphics_settings::RETAIL_DEFAULT_FOCAL_LENGTH,
    )
    .half_angle;
    lock(&mut app, true);
    for _ in 0..240 {
        app.update();
    }
    let view = camera_of(&app, cam);
    let off = angle_off_the_line(&view, player, target);
    assert!(
        off < half * 0.5,
        "settled near the line: {} deg against {} deg, {:?}",
        off.to_degrees(),
        half.to_degrees(),
        view.translation
    );
}

/// Circling a locked target, every frame keeps the eye inside the cone round the line from the
/// target through the player.
#[test]
fn circling_a_locked_target_holds_the_cone() {
    const RADIUS: f32 = 5.0;
    let target = Vec3::new(0.0, 1.0, 0.0);
    let at = |angle: f32| target + Vec3::new(RADIUS * angle.sin(), 0.0, RADIUS * angle.cos());
    let (mut app, me, cam) = lock_app(true, at(0.0), target);
    for _ in 0..10 {
        app.update();
    }
    lock(&mut app, true);
    for _ in 0..240 {
        app.update();
    }
    let half = super::super::locked_camera::lock_frame(
        RADIUS,
        kuluu_render::graphics_settings::RETAIL_DEFAULT_FOCAL_LENGTH,
    )
    .half_angle;
    // The locked side step: 3.75 y/s round the circle.
    let rate = 3.75 / RADIUS;
    let t0 = app.world().resource::<Time>().elapsed_secs();
    let mut elapsed = 0.0;
    while elapsed < 4.0 {
        app.update();
        elapsed = app.world().resource::<Time>().elapsed_secs() - t0;
        let player = at(rate * elapsed);
        app.world_mut()
            .entity_mut(me)
            .get_mut::<Transform>()
            .unwrap()
            .translation = player;
        let view = camera_of(&app, cam);
        assert!(
            angle_off_the_line(&view, player, target) <= half + 0.05,
            "{elapsed:.2}s: the eye left the cone"
        );
    }
}

/// A wider menu FOV widens the locked view instead of pulling the eye in to cancel it: the lock holds
/// the eye exactly where it holds it at the menu's retail FOV, and the wider projection shows more.
#[test]
fn a_wider_menu_fov_widens_the_lock_instead_of_closing_in() {
    const WIDE_MENU_FOV: f32 = 80.0;
    let player = Vec3::new(0.0, 1.0, 0.0);
    let target = Vec3::new(5.0, 1.0, 2.0);
    let settled_eye = |menu_fov: Option<f32>| {
        let (mut app, _me, cam) = lock_app(true, player, target);
        if let Some(fov) = menu_fov {
            app.world_mut()
                .resource_mut::<kuluu_render::GraphicsSettings>()
                .fov_deg = fov;
            app.world_mut()
                .resource_mut::<kuluu_render::ViewFov>()
                .focal_length = kuluu_render::ViewFov::focal_for_deg(fov);
        }
        for _ in 0..10 {
            app.update();
        }
        lock(&mut app, true);
        for _ in 0..240 {
            app.update();
        }
        camera_of(&app, cam).translation
    };
    let retail = settled_eye(None);
    let wide = settled_eye(Some(WIDE_MENU_FOV));
    assert!(
        (wide - retail).length() < 1e-3,
        "the wide menu FOV moved the locked eye: {retail:?} -> {wide:?}"
    );
}

/// Lock release: the free eye starts at the locked eye and stays there while the player stands, and
/// the yaw keeps the locked bearing, as the reference's one camera does.
#[test]
fn lock_release_keeps_the_locked_eye_and_bearing() {
    let player = Vec3::new(0.0, 1.0, 0.0);
    let (mut app, _me, cam) = lock_app(false, player, Vec3::new(5.0, 1.0, 0.0));
    // The free camera places the eye first, as it has before any lock in play.
    for _ in 0..10 {
        app.update();
    }
    let eye_free = camera_of(&app, cam).translation;
    lock(&mut app, true);
    for _ in 0..240 {
        app.update();
    }
    let eye_locked = camera_of(&app, cam).translation;
    let yaw_locked = app.world().resource::<ChaseCamera>().yaw;
    assert!(
        (eye_locked - eye_free).length() > 0.5,
        "the lock moved the eye: {eye_free:?} -> {eye_locked:?}"
    );

    lock(&mut app, false);
    for _ in 0..240 {
        app.update();
    }
    let eye_released = camera_of(&app, cam).translation;
    assert!(
        (eye_released - eye_locked).length() < 0.03,
        "the released eye stays at the locked eye: {eye_locked:?} -> {eye_released:?}"
    );
    let yaw = app.world().resource::<ChaseCamera>().yaw;
    assert!(
        (continuous_yaw(yaw_locked, yaw) - yaw_locked).abs() < 0.01,
        "the released yaw keeps the locked bearing: {yaw_locked} -> {yaw}"
    );
}

/// The reference's return from first person, replayed per frame. The eye holds at the
/// first-person spot while the look point eases from 5 yalms along the view back to the
/// player. The band then carries the eye out to its resting offset.
#[test]
fn first_person_return_matches_the_reference_free_camera() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../testdata/reference_first_person_return.json"
    ))
    .unwrap();
    let rows = fixture["samples"].as_array().unwrap();
    let first_free = fixture["first_free_frame"].as_u64().unwrap() as usize;
    let rise = fixture["pivot_rise"].as_f64().unwrap() as f32;
    let channel = |row: &serde_json::Value, key: &str| row[key].as_f64().unwrap() as f32;
    let (mut app, _me, cam) = lock_app(false, Vec3::ZERO, Vec3::Z * 50.0);
    // The reference ran two ticks a frame.
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        std::time::Duration::from_secs_f64(1.0 / 30.0),
    ));
    app.update();
    let anchor = third_person_anchor_y(None);
    // The player faces +Z, and first person stands the eye behind the body, looking ahead.
    let eye = Vec3::new(
        0.0,
        anchor + channel(&rows[0], "height") - rise,
        -channel(&rows[0], "offset"),
    );
    *app.world_mut().get_mut::<Transform>(cam).unwrap() = Transform::from_translation(eye)
        .looking_to(Vec3::new(0.0, channel(&rows[0], "slope"), 1.0), Vec3::Y);
    *app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;
    for _ in 1..first_free {
        app.update();
    }
    *app.world_mut().resource_mut::<CameraMode>() = CameraMode::Chase;
    for (frame, row) in rows.iter().enumerate().skip(first_free) {
        app.update();
        let view = camera_of(&app, cam);
        let offset = view.translation.xz().length();
        let height = view.translation.y - anchor + rise;
        let forward = view.forward();
        let pitch = forward.y.atan2(forward.xz().length());
        let expected_pitch = channel(row, "slope").atan();
        assert!(
            (offset - channel(row, "offset")).abs() < 0.03
                && (height - channel(row, "height")).abs() < 0.03,
            "frame {frame}: eye offset {offset}, height {height}; reference {row}"
        );
        assert!(
            (pitch - expected_pitch).abs() < 0.005,
            "frame {frame}: view pitch {pitch}, reference {expected_pitch}"
        );
    }
}

/// A wall behind the player cuts the return short: the band carries the eye out from the
/// first-person spot, and the pull-in stops it in front of the wall, where it settles. The
/// reference did the same with its back to a shed at Selbina.
#[test]
fn first_person_return_settles_in_front_of_a_wall_behind_the_player() {
    const WALL_Z: f32 = -2.0;
    let rest_offset = |wall: bool| {
        let (mut app, _me, cam) = lock_app(false, Vec3::ZERO, Vec3::Z * 50.0);
        if wall {
            app.insert_resource(ZoneCollisionBvh(Some(CollisionBvh::from_world_triangles(
                vec![
                    [
                        Vec3::new(-50.0, -50.0, WALL_Z),
                        Vec3::new(50.0, -50.0, WALL_Z),
                        Vec3::new(-50.0, 50.0, WALL_Z),
                    ],
                    [
                        Vec3::new(50.0, -50.0, WALL_Z),
                        Vec3::new(50.0, 50.0, WALL_Z),
                        Vec3::new(-50.0, 50.0, WALL_Z),
                    ],
                ],
            ))));
        }
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1.0 / 30.0),
        ));
        app.update();
        let eye = Vec3::new(0.0, third_person_anchor_y(None) + 0.5, -0.5);
        *app.world_mut().get_mut::<Transform>(cam).unwrap() =
            Transform::from_translation(eye).looking_to(Vec3::Z, Vec3::Y);
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;
        app.update();
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::Chase;
        let mut last = eye;
        for frame in 0..90 {
            app.update();
            last = camera_of(&app, cam).translation;
            assert!(
                !wall || last.z > WALL_Z,
                "frame {frame}: the eye {last} passed the wall"
            );
        }
        app.update();
        let settled = camera_of(&app, cam).translation;
        assert!(
            settled.distance(last) < 1e-3,
            "wall {wall}: the eye still moves at {settled}"
        );
        settled.xz().length()
    };
    let open = rest_offset(false);
    let walled = rest_offset(true);
    assert!(
        walled < open - 0.5 && walled < -WALL_Z,
        "the wall stops the eye at {walled}; open rest {open}"
    );
}

/// A zone or warp snap that arrives as first person ends drops the return: the eye lands on the
/// boom behind the player that frame instead of holding at the first-person spot.
#[test]
fn a_snap_as_first_person_ends_skips_the_return() {
    let (mut app, _me, cam) = lock_app(false, Vec3::ZERO, Vec3::Z * 50.0);
    app.update();
    let eye = Vec3::new(0.0, third_person_anchor_y(None) + 0.5, -0.5);
    *app.world_mut().get_mut::<Transform>(cam).unwrap() =
        Transform::from_translation(eye).looking_to(Vec3::Z, Vec3::Y);
    *app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;
    app.update();
    *app.world_mut().resource_mut::<CameraMode>() = CameraMode::Chase;
    app.world_mut().resource_mut::<ChaseCamera>().snap_to_anchor = true;
    app.update();
    let landed = camera_of(&app, cam).translation;
    let boom = app.world().resource::<ChaseCamera>().distance;
    assert!(
        landed.xz().length() > boom * 0.5,
        "the snapped eye sits on the boom, not the first-person spot: {landed}"
    );
    app.update();
    // The focus still rises from the feet, so only the eye's ground position is held.
    assert!(
        camera_of(&app, cam).translation.xz().distance(landed.xz()) < 0.05,
        "no return follows the snap"
    );
}

/// The input system's Q/E turn: yaw the camera now owes.
fn owe(app: &mut App, turn: f32) {
    app.world_mut().resource_mut::<ChaseCamera>().turn_owed += turn;
}

/// A Q/E turn the camera owes swings the whole rig round the player, with the spring on or off: the
/// first frame pays only part of it, so the camera trails the body, and then it lands exactly on the
/// turn with the eye at its own distance and height.
#[test]
fn an_owed_rotate_turn_swings_the_rig_round_the_player_and_settles() {
    const TURN: f32 = 0.3;
    const SETTLE_FRAMES: usize = 60;
    let player = Vec3::new(0.0, 1.0, 0.0);
    let bearing = |t: &Transform| (t.translation.x - player.x).atan2(t.translation.z - player.z);
    let reach =
        |t: &Transform| Vec2::new(t.translation.x - player.x, t.translation.z - player.z).length();
    for spring in [true, false] {
        let (mut app, _me, cam) = lock_app(spring, player, Vec3::new(0.0, 1.0, 50.0));
        for _ in 0..10 {
            app.update();
        }
        let before = camera_of(&app, cam);
        let yaw_before = app.world().resource::<ChaseCamera>().yaw;
        owe(&mut app, TURN);
        app.update();
        let first = app.world().resource::<ChaseCamera>().yaw - yaw_before;
        assert!(
            first > 0.0 && first < TURN * 0.5,
            "spring {spring}: the first frame pays {first} rad of {TURN}"
        );
        for _ in 0..SETTLE_FRAMES {
            app.update();
        }
        let chase = app.world().resource::<ChaseCamera>();
        assert_eq!(chase.turn_owed, 0.0, "spring {spring}: the turn is paid");
        assert!(
            (chase.yaw - yaw_before - TURN).abs() < 1e-4,
            "spring {spring}: the camera turned {} rad, want {TURN}",
            chase.yaw - yaw_before
        );
        let after = camera_of(&app, cam);
        let swung = continuous_yaw(0.0, bearing(&after) - bearing(&before));
        assert!(
            (swung - TURN).abs() < 1e-4,
            "spring {spring}: the eye swung {swung} rad round the player, want {TURN}"
        );
        assert!(
            (reach(&after) - reach(&before)).abs() < 1e-4
                && (after.translation.y - before.translation.y).abs() < 1e-4,
            "spring {spring}: the swing kept the eye's distance and height: {:?} -> {:?}",
            before.translation,
            after.translation
        );
    }
}

/// A lock, or the player turning the camera, takes it back from a Q/E turn it still owes.
#[test]
fn a_lock_or_a_manual_turn_drops_an_owed_rotate_turn() {
    const TURN: f32 = 1.0;
    const MANUAL_TURN: f32 = 0.1;
    let player = Vec3::new(0.0, 1.0, 0.0);
    let (mut app, _me, _cam) = lock_app(true, player, Vec3::new(5.0, 1.0, 2.0));
    for _ in 0..10 {
        app.update();
    }
    owe(&mut app, TURN);
    lock(&mut app, true);
    app.update();
    assert_eq!(
        app.world().resource::<ChaseCamera>().turn_owed,
        0.0,
        "a lock takes the camera"
    );
    lock(&mut app, false);
    for _ in 0..120 {
        app.update();
    }
    owe(&mut app, TURN);
    app.world_mut().resource_mut::<ChaseCamera>().yaw += MANUAL_TURN;
    app.update();
    assert_eq!(
        app.world().resource::<ChaseCamera>().turn_owed,
        0.0,
        "a manual turn takes the camera"
    );
}

#[test]
fn lift_deck_carries_the_rig_down_as_well_as_up() {
    use ffxi_dat::zone_interaction::ZoneInteraction;
    use kuluu_render::elevators::{Shaft, ShaftDir, ZoneElevators};
    const SHAFT: [u8; 4] = *b"@3x0";
    let mut lifts = ZoneElevators::default();
    lifts.insert_shaft(Shaft {
        rect: ZoneInteraction {
            position: [0.0, -10.0, 0.0],
            rect_class: 0,
            orientation: [0.0; 3],
            size: [4.0, 40.0, 4.0],
            source_id: ffxi_dat::datid::DatId(SHAFT),
            dest_id: None,
            param: 0,
            terrain_flags: 0,
            map_id: 0,
            elevator_bottom_y: 0.0,
            elevator_top_y: -12.0,
        },
        dir: ShaftDir::default(),
    });
    // Bevy feet: up is +y, and the deck stands at wire z -28 (28 up).
    lifts.set_height(u32::from_le_bytes(SHAFT), -27.5);
    let rise = lift_carry(&lifts, Vec3::new(0.0, 27.4, 0.0), Vec3::new(0.0, 27.5, 0.0));
    assert!((rise - 0.1).abs() < 1e-5, "{rise}");
    lifts.set_height(u32::from_le_bytes(SHAFT), -27.3);
    let drop = lift_carry(&lifts, Vec3::new(0.0, 27.4, 0.0), Vec3::new(0.0, 27.3, 0.0));
    assert!((drop + 0.1).abs() < 1e-5, "{drop}");
    // Off the deck, a fall keeps the ordinary rule: nothing carries the rig.
    let outside = lift_carry(
        &lifts,
        Vec3::new(30.0, 27.4, 0.0),
        Vec3::new(30.0, 27.0, 0.0),
    );
    assert_eq!(outside, 0.0);
}

#[test]
fn band_runs_whole_ticks_of_at_least_one_reference_frame() {
    let ticks = |dt_ticks: &[f32]| {
        let mut carry = 0.0;
        dt_ticks
            .iter()
            .map(|&t| {
                let rate = super::super::input::RETAIL_MOVE_TICKS_PER_SEC;
                (band_seconds(t / rate, &mut carry) * rate).round() as u32
            })
            .collect::<Vec<_>>()
    };
    // Jitter around the 30 FPS frame still runs two ticks a frame, and a long frame drops its part
    // tick.
    assert_eq!(ticks(&[1.96, 2.05, 2.69, 1.9999]), [2, 2, 2, 2]);
    // A short frame runs no band and gives its time to the next frame.
    assert_eq!(ticks(&[0.94, 2.2, 0.33, 6.48]), [0, 3, 0, 6]);
    // One tick a frame at 60 FPS runs the band every other frame.
    assert_eq!(ticks(&[1.0, 1.0, 1.0, 1.0]), [0, 2, 0, 2]);
}

/// A furnishing placed between the look point and the eye: its mesh shortens the camera ray only
/// while the Furniture Camera Collision switch is on.
#[test]
fn furniture_meshes_shorten_the_camera_ray_only_while_the_switch_is_on() {
    #[derive(Resource, Default)]
    struct Hits(Option<f32>, Option<f32>);
    fn probe(
        mut hits: ResMut<Hits>,
        placed: Query<Entity, With<PlacedFurniture>>,
        children: Query<&Children>,
        bvhs: Query<&CollisionBvh>,
    ) {
        let zone = CollisionBvh::from_world_triangles(Vec::new());
        let [off, on] = [false, true].map(|on| {
            let furniture = camera_furniture(on, &placed, &children, &bvhs);
            CameraWorld {
                zone: &zone,
                doors: None,
                furniture: &furniture,
            }
            .ray_cast(Vec3::ZERO, Vec3::Z, 3.0)
        });
        *hits = Hits(off, on);
    }
    let mut app = App::new();
    app.init_resource::<Hits>().add_systems(Update, probe);
    let mesh = CollisionBvh::from_world_triangles(vec![[
        Vec3::new(-1.0, -1.0, 2.0),
        Vec3::new(1.0, -1.0, 2.0),
        Vec3::new(0.0, 1.0, 2.0),
    ]]);
    let root = app
        .world_mut()
        .spawn(PlacedFurniture(kuluu_snapshot::FurnishingPlacement {
            container: 1,
            slot: 1,
            item: 61,
            floor: 0,
            column: 10,
            level: 0,
            row: 10,
            rotation: 0,
            growth: 0,
            seed: 0,
            mannequin: None,
        }))
        .id();
    app.world_mut().spawn((mesh, ChildOf(root)));
    app.update();
    let hits = app.world().resource::<Hits>();
    assert_eq!(hits.0, None);
    assert_eq!(hits.1, Some(2.0));
}

/// Recorded reference frames of a held turn in a furnished Mog House: each row is the azimuth, the eye
/// distance of the frame before and the eye distance the reference drew, in yalms
/// (docs/furniture-camera-collision-strip-rule-observations-20261223.json). One frame is four ticks.
#[test]
fn a_held_turn_among_furnishings_repeats_the_recorded_reference_eye() {
    const FURNISHINGS: [(u16, i8, i8); 3] = [(77, 4, 11), (124, 10, 10), (24, 13, 13)];
    const LOOK: Vec3 = Vec3::new(0.0, 1.14, 0.0);
    const TOLERANCE: f32 = 0.03;
    const FRAMES: [(f32, f32, f32); 16] = [
        // The near face of the bookshelf end post stops the eye.
        (-57.59, 3.0, 0.359),
        (-63.99, 0.359, 0.307),
        (-70.39, 0.307, 0.270),
        // The ray crosses the post, and no face that stops the camera lies on it.
        (-76.79, 0.270, 2.036),
        (-83.19, 2.036, 2.869),
        (-108.79, 0.626, 2.328),
        (-114.38, 0.553, 2.275),
        // A shelf upright, then the far face of the post.
        (-89.59, 2.869, 1.401),
        (-95.99, 1.401, 0.607),
        (-102.39, 0.607, 0.626),
        // The wardrobe.
        (93.28, 3.0, 0.652),
        (98.88, 3.0, 0.664),
        (99.67, 0.652, 0.667),
        (164.47, 0.345, 2.106),
        (168.01, 0.014, 0.371),
        (168.83, 0.100, 0.355),
    ];
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let read = |file_id: u32| {
        let location = root.resolve(file_id).unwrap();
        std::fs::read(location.path_under(&root)).unwrap()
    };
    let table = ffxi_dat::furnishing::FurnishingTable::parse(&read(
        ffxi_dat::furnishing::FURNISHING_DATA_FILE_ID,
    ))
    .unwrap();
    let mut meshes = Vec::new();
    for (item, column, row) in FURNISHINGS {
        let cell = ffxi_dat::furnishing::FurnishingCell {
            floor: 0,
            column,
            level: 0,
            row,
            rotation: 0,
        };
        let (position, yaw) = table.record(item).unwrap().floor_pose(cell).unwrap();
        let place = kuluu_render::dat_mzb::placement_bevy_transform(
            Vec3::ONE,
            Vec3::new(0.0, yaw, 0.0),
            Vec3::from_array(position),
        );
        let file_id = ffxi_dat::vehicle::static_model_file_id(u32::from(item)).unwrap();
        let chunks = ffxi_dat::walk(&read(file_id))
            .filter_map(Result::ok)
            .enumerate()
            .filter(|(_, chunk)| chunk.kind == ffxi_dat::ChunkKind::Mmb as u8)
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        for chunk in chunks {
            for part in kuluu_render::dat_mmb::load_mmb(&root, file_id, chunk)
                .unwrap()
                .submeshes
            {
                let corner =
                    |i: u32| place.transform_point3(Vec3::from_array(part.positions[i as usize]));
                let faces = part.camera_faces.expect("a furnishing stores strips");
                meshes.push(CollisionBvh::from_world_triangles(
                    faces
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .map(|t| t.map(corner))
                        .collect(),
                ));
            }
        }
    }
    let zone = CollisionBvh::from_world_triangles(Vec::new());
    let furniture = meshes.iter().collect::<Vec<_>>();
    let world = CameraWorld {
        zone: &zone,
        doors: None,
        furniture: &furniture,
    };
    for (azimuth, before, recorded) in FRAMES {
        let (x, z) = azimuth.to_radians().sin_cos();
        let start = LOOK + Vec3::new(x, 0.0, -z) * before;
        let seconds = 4.0 / super::super::input::RETAIL_MOVE_TICKS_PER_SEC;
        let (eye, height) = follow_free_eye(start, LOOK, seconds, Vec3::Z, None, false, &mut 0.0);
        let trail = &mut EyeTrail::default();
        let eye = meet_terrain(start, eye, LOOK, height.holdoff, false, trail, &world);
        let eye = finish_free_eye(Some(start), eye, LOOK, &world);
        let drawn = Vec2::new(eye.x, eye.z).length();
        assert!(
            (drawn - recorded).abs() < TOLERANCE,
            "azimuth {azimuth}: drew {drawn}, the reference drew {recorded}"
        );
    }
}

/// Walks under an eye that starts almost overhead, then reverses, on 30 Hz terrain frames with
/// `renders[i]` render frames of those durations (milliseconds) between two terrain frames.
/// Returns the follow yaw after each terrain frame.
fn overhead_reversal_yaws(renders: &[&[u64]]) -> Vec<f32> {
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_render::components::CurrRenderPos;
    use kuluu_render::scene::SelfMotionCadence;

    let period = 2.0 / super::super::input::RETAIL_MOVE_TICKS_PER_SEC;
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(CameraMode::Chase)
        .insert_resource(kuluu_render::GraphicsSettings::default())
        .insert_resource(SceneState::default())
        .init_resource::<ZoneCollisionBvh>()
        .insert_resource(kuluu_render::camera::CameraStepSmoothing::default())
        .init_resource::<kuluu_render::cutscene::CutsceneMode>()
        .init_resource::<kuluu_render::lock_on::LockOn>()
        .init_resource::<kuluu_render::ViewFov>()
        .init_resource::<CameraRig>()
        .insert_resource(SelfMotionCadence {
            enabled: true,
            period,
            span: period,
            ..Default::default()
        })
        .insert_resource(ChaseCamera {
            synced_initial: true,
            pitch: 1.55,
            distance: 3.0,
            ..Default::default()
        })
        .add_systems(Update, resolve_camera);
    let start = Vec3::new(10.0, 0.0, -4.0);
    let player = app
        .world_mut()
        .spawn((
            IsSelf,
            Transform::from_translation(start),
            CurrRenderPos(start),
        ))
        .id();
    app.world_mut()
        .spawn((OperatorCamera, Transform::default()));
    app.update();

    let mut position = start;
    // Toward the eye and past it, then back and off to one side.
    let steps = std::iter::repeat_n(Vec3::new(0.02, 0.0, 0.15), 8)
        .chain([Vec3::new(-0.02, 0.0, -0.15), Vec3::new(0.16, 0.0, 0.05)])
        .chain(std::iter::repeat_n(Vec3::new(0.16, 0.0, 0.05), 8));
    steps
        .enumerate()
        .map(|(i, delta)| {
            let previous = position;
            position += delta;
            app.world_mut().get_mut::<CurrRenderPos>(player).unwrap().0 = position;
            app.world_mut().resource_mut::<SelfMotionCadence>().advanced = true;
            app.world_mut()
                .run_system_once(step_camera_on_terrain_frame)
                .unwrap();
            app.world_mut().resource_mut::<SelfMotionCadence>().advanced = false;
            let yaw = app.world().resource::<ChaseCamera>().yaw;
            // The drawn player lags between the two terrain frames by the render phase.
            for &millis in renders[i % renders.len()] {
                app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                    std::time::Duration::from_millis(millis),
                ));
                app.world_mut()
                    .get_mut::<Transform>(player)
                    .unwrap()
                    .translation = previous.lerp(position, millis as f32 / 100.0);
                app.update();
            }
            assert_eq!(
                yaw,
                app.world().resource::<ChaseCamera>().yaw,
                "a render frame turned the follow yaw"
            );
            yaw
        })
        .collect()
}

#[test]
fn follow_yaw_does_not_depend_on_render_frame_timing() {
    let steady = overhead_reversal_yaws(&[&[33]]);
    let turned = steady.last().unwrap() - steady[0];
    assert!(
        turned.abs() > 0.2,
        "the walk turns the follow yaw: {steady:?}"
    );
    assert_eq!(steady, overhead_reversal_yaws(&[&[8, 8, 9, 8]]));
    assert_eq!(steady, overhead_reversal_yaws(&[&[50], &[], &[17, 41]]));
}

/// A floor the seat's look point lies under, as at the Attohwa spot of kuluu-next-f6s0.31.12: the
/// ray from the placement look point to the eye behind hits it 0.34 yalm out.
fn floor_over_the_placement_look() -> CollisionBvh {
    const HEIGHT: f32 = PLACEMENT_LOOK_RISE + 0.12;
    CollisionBvh::from_world_triangles(vec![
        [
            Vec3::new(-50.0, HEIGHT, -50.0),
            Vec3::new(50.0, HEIGHT, -50.0),
            Vec3::new(-50.0, HEIGHT, 50.0),
        ],
        [
            Vec3::new(50.0, HEIGHT, -50.0),
            Vec3::new(50.0, HEIGHT, 50.0),
            Vec3::new(-50.0, HEIGHT, 50.0),
        ],
    ])
}

/// Heading 0 seats the camera behind on -x.
#[test]
fn a_seat_waits_for_zone_collision_and_tests_its_placement_pose_then() {
    let (mut app, _, camera) = lock_app(false, Vec3::ZERO, Vec3::Z * 50.0);
    app.update();
    app.world_mut().resource_mut::<ChaseCamera>().snap_to_anchor = true;
    for _ in 0..90 {
        app.update();
        let eye = camera_of(&app, camera).translation;
        assert!(eye.x < -3.0, "held behind without collision: {eye}");
    }
    app.insert_resource(ZoneCollisionBvh(Some(floor_over_the_placement_look())));
    app.update();
    let eye = camera_of(&app, camera).translation;
    assert!(
        eye.x > 0.0 && eye.x < 0.5,
        "the first frame with collision carries the eye past the placement look point: {eye}"
    );
}

#[test]
fn a_seat_with_zone_collision_tests_its_placement_pose_at_once() {
    let (mut app, _, camera) = lock_app(false, Vec3::ZERO, Vec3::Z * 50.0);
    app.insert_resource(ZoneCollisionBvh(Some(floor_over_the_placement_look())));
    app.update();
    app.world_mut().resource_mut::<ChaseCamera>().snap_to_anchor = true;
    app.update();
    let eye = camera_of(&app, camera).translation;
    assert!(eye.x > 0.0 && eye.x < 0.5, "{eye}");
}

/// The solid lower part of the invisible box round two benches in Southern San d'Oria, 0.83 high.
/// The camera passes through the part above it.
fn bench_box() -> CollisionBvh {
    const TOP: f32 = -0.83;
    let corners = [
        (122.38, 81.50),
        (123.20, 80.69),
        (127.25, 84.78),
        (126.43, 85.59),
    ];
    let mut triangles = Vec::new();
    for (i, (x0, z0)) in corners.into_iter().enumerate() {
        let (x1, z1) = corners[(i + 1) % corners.len()];
        let [a, b, c, d] = [
            from_ffxi(x0, 0.0, z0),
            from_ffxi(x1, 0.0, z1),
            from_ffxi(x1, TOP, z1),
            from_ffxi(x0, TOP, z0),
        ];
        triangles.extend([[a, b, c], [a, c, d]]);
    }
    CollisionBvh::from_world_triangles(triangles)
}

/// The eye's standoff from the body and its height over the feet on the first frame at 15 FPS and
/// at rest, for a seat at `requested` whose body stands at `body`, both zone x and z.
fn seats_by_the_bench(
    requested: (f32, f32),
    body: (f32, f32),
    look_over_feet: f32,
    in_zone: bool,
) -> [(f32, f32); 2] {
    let span = look_over_feet / kuluu_render::nameplate_locator::ANCHOR_SPAN_SCALE;
    let requested = from_ffxi(requested.0, 0.0, requested.1);
    let feet = from_ffxi(body.0, 0.0, body.1);
    let (mut app, player, camera) = lock_app(false, feet, feet + Vec3::Z * 50.0);
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        TEST_FRAME * 4,
    ));
    app.world_mut().entity_mut(player).insert(BakedActor {
        min_mesh_y: 0.0,
        actor_height: span,
        skeleton_span: Some(span),
    });
    app.update();
    app.insert_resource(ZoneCollisionBvh(Some(bench_box())));
    {
        let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
        chase.snap_to_anchor = true;
        chase.snap_in_zone = in_zone;
        chase.seat_shift = Vec2::new(requested.x - feet.x, requested.z - feet.z);
    }
    [1, 90].map(|frames| {
        let eye = eye_after(&mut app, camera, frames) - feet;
        (Vec2::new(eye.x, eye.z).length(), eye.y)
    })
}

/// Southern San d'Oria (123.4, 0, 82) and (125, 0, 82) facing +x
/// (docs/camera-low-furniture-rule-implement-084c-w212-20261224.json). At the first spot the player
/// stands inside the box. At the second the box pushes the body 0.35 aside, and the seat stays.
#[test]
fn a_placement_inside_the_zone_seats_over_low_furniture_as_the_reference_does() {
    const SPOT: (f32, f32) = (123.4, 82.0);
    const PUSHED: ((f32, f32), (f32, f32)) = ((125.0, 82.0), (125.248, 81.755));
    const STANDING: f32 = 1.14;
    const COSTUMED: f32 = 0.558;
    for (requested, body, look, first, rest) in [
        (SPOT, SPOT, STANDING, (4.0, 2.438), (4.0, 2.64)),
        (PUSHED.0, PUSHED.1, STANDING, (4.255, 2.438), (4.255, 2.64)),
        (SPOT, SPOT, COSTUMED, (0.057, 0.561), (0.025, 0.558)),
    ] {
        let seats = seats_by_the_bench(requested, body, look, true);
        for ((back, up), (expected_back, expected_up)) in seats.into_iter().zip([first, rest]) {
            assert!(
                (back - expected_back).abs() < 0.02 && (up - expected_up).abs() < 0.02,
                "{requested:?} look {look}: {seats:?}"
            );
        }
    }
}

/// The reference's zone-in at the same spot tests the low pose, which the box stops: it rests 3.0
/// back with the eye under the look point.
#[test]
fn a_zone_in_by_low_furniture_still_tests_its_low_pose() {
    const SPOT: (f32, f32) = (123.4, 82.0);
    let [_, (back, up)] = seats_by_the_bench(SPOT, SPOT, 1.14, false);
    assert!((back - 3.0).abs() < 0.05, "{back}");
    assert!(up < 1.0, "{up}");
}

#[test]
fn a_player_who_walked_off_the_placement_drops_its_terrain_test() {
    let (mut app, player, camera) = lock_app(false, Vec3::ZERO, Vec3::Z * 50.0);
    app.update();
    app.world_mut().resource_mut::<ChaseCamera>().snap_to_anchor = true;
    app.update();
    app.world_mut()
        .get_mut::<Transform>(player)
        .unwrap()
        .translation
        .z += 2.0 * PLACEMENT_LEFT_YALMS;
    app.update();
    app.insert_resource(ZoneCollisionBvh(Some(floor_over_the_placement_look())));
    app.update();
    let eye = camera_of(&app, camera).translation;
    assert!(eye.x < -1.0, "{eye}");
}

/// A wall across x = -`back`, behind a camera seated on -x, from `low` to `high`.
fn wall_behind(back: f32, low: f32, high: f32) -> [[Vec3; 3]; 2] {
    let corner = |y: f32, z: f32| Vec3::new(-back, y, z);
    [
        [corner(low, -5.0), corner(low, 5.0), corner(high, 5.0)],
        [corner(low, -5.0), corner(high, 5.0), corner(high, -5.0)],
    ]
}

/// A level face at `height` that starts `back` behind the player and runs on past the camera.
fn slab_behind(back: f32, height: f32) -> [[Vec3; 3]; 2] {
    let corner = |x: f32, z: f32| Vec3::new(-x, height, z);
    let far = back + 5.0;
    [
        [corner(back, -5.0), corner(far, -5.0), corner(far, 5.0)],
        [corner(back, -5.0), corner(far, 5.0), corner(back, 5.0)],
    ]
}

fn eye_after(app: &mut App, camera: Entity, frames: usize) -> Vec3 {
    for _ in 0..frames {
        app.update();
    }
    camera_of(app, camera).translation
}

/// The eye before the collision of `world` arrives, on the frame it arrives, and at rest, for a
/// `!pos` whose placement lies `seed` over the feet the body settles on. The feet settle on the
/// origin and the look point 1.14 over them, both as at the recorded spots.
fn eyes_after_placement(seed: f32, world: Vec<[Vec3; 3]>) -> [Vec3; 3] {
    let world = CollisionBvh::from_world_triangles(world);
    eyes_after_teleport(Vec3::Y * seed, Vec3::ZERO, 0, world)
}

/// [`eyes_after_placement`] for a `!pos` to `seed` with `heading`, whose body settles on `feet`.
fn eyes_after_teleport(seed: Vec3, feet: Vec3, heading: u8, world: CollisionBvh) -> [Vec3; 3] {
    let (mut app, player, camera) = lock_app(false, seed, Vec3::Z * 50.0);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_pos
        .heading = heading;
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        TEST_FRAME * 2,
    ));
    app.world_mut().entity_mut(player).insert(BakedActor {
        min_mesh_y: 0.0,
        actor_height: 1.9,
        skeleton_span: Some(1.9),
    });
    app.update();
    app.world_mut().resource_mut::<ChaseCamera>().snap_to_anchor = true;
    app.update();
    app.world_mut()
        .get_mut::<Transform>(player)
        .unwrap()
        .translation = feet;
    let blind = eye_after(&mut app, camera, 45);
    app.insert_resource(ZoneCollisionBvh(Some(world)));
    let arrival = eye_after(&mut app, camera, 1);
    [blind, arrival, eye_after(&mut app, camera, 60)]
}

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
        "../../../../docs/camera-placement-push-out-rule-implement-084c-w140-20261224.json"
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
        "../../../../docs/camera-zone-in-collision-seat-observations-20261223.json"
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

/// The rays from the look point of the Yorcia site P spot (kuluu-next-0cy.37), fitted to the
/// reference's two held poses: the level eye stops at standoff 1.026 and the tilted one at 0.101
/// with pitch 0.455. A ray steeper than 0.69 hits within [`EYE_HIT_STANDOFF`].
struct SitePOverhang;

impl CameraGeometry for SitePOverhang {
    fn ray_cast(&self, origin: Vec3, dir: Vec3, max_t: f32) -> Option<f32> {
        const LEAN: f32 = 1.30;
        if origin != Vec3::ZERO {
            return None;
        }
        let pitch = dir.y.atan2(Vec2::new(dir.x, dir.z).length());
        let t = 1.526 * LEAN.cos() / (pitch - LEAN).cos();
        (t < max_t).then_some(t)
    }
}

fn tilt_at_site_p(rises: &[f32]) -> Vec<Vec3> {
    let mut eye = Vec3::new(-1.026, 0.0, 0.0);
    let mut height = None;
    let mut trail = EyeTrail::default();
    rises
        .iter()
        .map(|&rise| {
            let tilt = Tilt {
                pivot: Vec3::ZERO,
                rise,
                fallback: Vec3::NEG_X,
                height,
                outer_pull: true,
            };
            let (next, holdoff) =
                tilt_free_eye(eye, tilt, &mut 0.0, &mut trail, Some(&SitePOverhang));
            eye = next;
            height = Some(EyeHeight {
                gap: eye.y.abs(),
                holdoff,
            });
            eye
        })
        .collect()
}

#[test]
fn a_held_tilt_settles_on_the_reference_pose_without_passing_the_look_point() {
    let one_frame = CAMERA_EYE_RISE_YALMS_PER_SEC / 30.0;
    let eyes = tilt_at_site_p(&[one_frame; 90]);
    for eye in &eyes {
        assert!(eye.x < 0.0, "{eyes:?}");
    }
    let held = eyes[89];
    let pitch = held.y.atan2(-held.x);
    assert!((pitch - 0.455).abs() < 0.04, "{held} pitch {pitch}");
    assert!((-held.x - 0.101).abs() < 0.04, "{held}");
}

/// Several frames of rise arriving on one camera frame, as a slow render frame or a whole pitch
/// request delivers them.
#[test]
fn a_piled_up_tilt_never_carries_the_eye_past_the_look_point() {
    let one_frame = CAMERA_EYE_RISE_YALMS_PER_SEC / 30.0;
    for frames in [2.0, 3.0, 4.0, 7.0] {
        for eye in tilt_at_site_p(&[one_frame * frames; 30]) {
            assert!(eye.x < 0.0, "{frames} frames of rise: {eye}");
        }
    }
    // The key-drive request of 0.359 rad at the 4.0 standoff.
    for eye in tilt_at_site_p(&[1.4, 0.0, one_frame, 1.4]) {
        assert!(eye.x < 0.0, "{eye}");
    }
}

/// Camera steps that split the held key's frames unevenly, as a jittered frame clock does.
#[test]
fn an_uneven_held_tilt_keeps_the_held_pose() {
    let one_frame = CAMERA_EYE_RISE_YALMS_PER_SEC / 30.0;
    let shares = [0.5, 2.0, 2.0, 0.5, 2.5, 1.0, 0.5, 1.5];
    let rises: Vec<f32> = (0..96)
        .map(|i| one_frame * shares[i % shares.len()])
        .collect();
    for eye in &tilt_at_site_p(&rises)[32..] {
        let pitch = eye.y.atan2(-eye.x);
        assert!(eye.x < 0.0 && (pitch - 0.455).abs() < 0.08, "{eye} {pitch}");
    }
}

/// A terrain frame inside a held tilt rises for its own time, whatever pitch change the input
/// frames left on it: none, one frame's or two.
#[test]
fn a_terrain_frame_inside_a_held_tilt_rises_for_its_own_time() {
    let frame = 1.0 / 30.0;
    let one_frame = CAMERA_EYE_RISE_YALMS_PER_SEC * frame;
    for now in [0.4, 0.42, 0.44] {
        let rise = tilt_rise(Some((0.4, now)), ChaseCamera::DIST_MIN, 1.0, true, frame);
        assert_eq!(rise, Some(one_frame));
    }
    let down = tilt_rise(Some((0.4, 0.4)), ChaseCamera::DIST_MIN, -1.0, true, frame);
    assert_eq!(down, Some(-one_frame));
}

/// The held frames covered the hold's time, so the pitch an input frame added after the last of
/// them is not paid again. Without a hold the pitch change sets the rise.
#[test]
fn a_released_tilt_owes_no_rise_and_a_pitch_change_alone_does() {
    let frame = 1.0 / 30.0;
    let distance = ChaseCamera::DIST_MIN;
    assert_eq!(
        tilt_rise(Some((0.4, 0.42)), distance, 0.0, true, frame),
        None
    );
    assert_eq!(
        tilt_rise(Some((0.4, 0.4)), distance, 0.0, false, frame),
        None
    );
    assert_eq!(tilt_rise(None, distance, 0.0, false, frame), None);
    let rise = tilt_rise(Some((0.4, 0.42)), distance, 0.0, false, frame);
    assert!(rise.is_some_and(|rise| rise > 0.0), "{rise:?}");
}

/// A pitch request on an eye at or near the vertical, as a body that fell far under its eye leaves
/// it. The rise it prices must not carry the eye out of the finite range, and the next frame runs
/// on from it.
#[test]
fn a_pitch_jump_from_a_near_vertical_eye_stays_finite_and_the_next_frame_runs() {
    let frame = 1.0 / 30.0;
    let pivot = Vec3::Y;
    let height = 200.0;
    for ground in [0.0, 1.0] {
        let eye = pivot + Vec3::new(0.0, height, ground);
        let last = height.atan2(ground);
        let rise = tilt_rise(
            Some((last, ChaseCamera::resting_pitch())),
            ChaseCamera::RESTING_STANDOFF,
            0.0,
            false,
            frame,
        )
        .expect("the pitch changed");
        assert_eq!(rise, -TILT_MAX_RISE, "ground={ground}");

        let tilt = Tilt {
            pivot,
            rise,
            fallback: Vec3::Z,
            height: None,
            outer_pull: true,
        };
        let mut trail = EyeTrail::default();
        let (tilted, holdoff) =
            tilt_free_eye(eye, tilt, &mut 0.0, &mut trail, None::<&CollisionBvh>);
        assert!(tilted.is_finite(), "ground={ground}: {tilted}");
        assert!(tilted.y < eye.y, "ground={ground}: {tilted}");

        let held = EyeHeight {
            gap: (tilted.y - pivot.y).abs(),
            holdoff,
        };
        let (next, _) = follow_free_eye(tilted, pivot, frame, Vec3::Z, Some(held), false, &mut 0.0);
        assert!(next.is_finite(), "ground={ground}: {next}");
        assert!(
            next.distance(pivot) <= tilted.distance(pivot).max(ChaseCamera::DIST_MAX),
            "ground={ground}: {next} from {tilted}"
        );
    }
}
