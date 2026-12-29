//! The harness census groups live generators by chunk id and counts their live elements.

use super::*;

/// The La Theine spray emitter (`effe/wata`), as a FFXI-frame position.
const SPRAY: Vec3 = Vec3::new(369.794, 51.375, 296.825);

fn zone_generator(directory: &[u8; 4], name: &[u8; 4], frames: usize) -> LiveGenerator {
    let mut g = live(def(400.0, 50.0, 1), 1.0e9);
    g.origin = Vec3::new(SPRAY.x, -SPRAY.y, -SPRAY.z);
    g.chunk_label = Some(ChunkLabel {
        directory: *directory,
        name: *name,
    });
    for _ in 0..frames {
        advance(&mut g, 1.0);
    }
    g
}

/// A fixture zone: two copies of one `wata` generator, a second `wata` generator, and a
/// routine generator that shares an id with the first.
fn fixture_zone() -> ParticleSimulator {
    let mut routine = live(def(400.0, 50.0, 1), 1.0e9);
    routine.origin_routine = Some(RoutineOrigin {
        owner: Entity::PLACEHOLDER,
        target: None,
        gen_id: *b"wta4",
        routine: *b"sp00",
    });
    routine.def_directory = *b"spdr";
    for _ in 0..60 {
        advance(&mut routine, 1.0);
    }
    ParticleSimulator {
        generators: vec![
            zone_generator(b"wata", b"wta4", 120),
            zone_generator(b"wata", b"wta2", 120),
            zone_generator(b"wata", b"wta4", 60),
            routine,
        ],
        ..Default::default()
    }
}

#[test]
fn census_groups_by_directory_and_id_and_counts_live_elements() {
    let sim = fixture_zone();
    let expected: Vec<usize> = sim.generators.iter().map(|g| g.particles.len()).collect();
    assert!(
        expected.iter().all(|&n| n > 0),
        "every fixture generator emitted"
    );

    let rows = sim.generator_census(None);
    let keys: Vec<_> = rows.iter().map(|r| (r.kind, r.directory, r.id)).collect();
    assert_eq!(
        keys,
        [
            (GeneratorKind::Zone, *b"wata", *b"wta4"),
            (GeneratorKind::Zone, *b"wata", *b"wta2"),
            (GeneratorKind::Routine, *b"spdr", *b"wta4"),
        ]
    );
    assert_eq!(rows[0].instances, 2);
    assert_eq!(rows[0].emitting, 2);
    assert_eq!(rows[0].live_particles, expected[0] + expected[2]);
    assert_eq!(rows[1].live_particles, expected[1]);
    assert_eq!(rows[2].live_particles, expected[3]);
}

#[test]
fn census_reports_positions_in_the_ffxi_frame() {
    let sim = fixture_zone();
    let row = &sim.generator_census(Some(*b"wta2"))[0];
    assert!(row.first_origin.distance(SPRAY) < 1e-3);
    let world = row.first_particle_world.expect("a live particle");
    let local = row.first_particle_local.expect("a live particle");
    assert!((world - SPRAY - local).length() < 1e-3);
    let g = &sim.generators[1];
    let newest = g
        .particles
        .iter()
        .min_by(|a, b| a.age_frames.total_cmp(&b.age_frames))
        .expect("a live particle");
    let bevy = particle_world(g, newest);
    assert!(world.distance(Vec3::new(bevy.x, -bevy.y, -bevy.z)) < 1e-3);
}

#[test]
fn census_lists_elements_newest_first_with_their_ages() {
    let mut g = zone_generator(b"wata", b"wta4", 120);
    assert!(g.particles.len() >= 3, "the fixture emitted three elements");
    g.particles.truncate(3);
    for (p, age) in g.particles.iter_mut().zip([30.0, 2.0, 11.0]) {
        p.age_frames = age;
        p.life_frames = 100.0;
    }
    let sim = ParticleSimulator {
        generators: vec![g],
        ..Default::default()
    };
    let row = &sim.generator_census(None)[0];
    let ages: Vec<f32> = row.elements.iter().map(|e| e.age_frames).collect();
    assert_eq!(ages, [2.0, 11.0, 30.0]);
    let slots: Vec<usize> = row.elements.iter().map(|e| e.index).collect();
    assert_eq!(slots, [1, 2, 0]);
    assert_eq!(row.elements[0].remaining_frames, 98.0);
    let newest = row.first_particle_world.expect("a live particle");
    assert!(newest.distance(row.elements[0].world) < 1e-3);
    let local = row.first_particle_local.expect("a live particle");
    assert!(local.distance(row.elements[0].local) < 1e-3);
}

#[test]
fn census_filter_selects_a_directory_or_one_id() {
    let mut sim = fixture_zone();
    sim.generators[2].stopped = true;
    let by_dir = sim.generator_census(Some(*b"wata"));
    assert_eq!(by_dir.len(), 2);
    assert_eq!(
        by_dir[0].emitting, 1,
        "a stopped instance still counts but does not emit"
    );
    let by_id = sim.generator_census(Some(*b"wta4"));
    assert_eq!(by_id.len(), 2, "the zone and routine wta4 rows");
    assert!(sim.generator_census(Some(*b"none")).is_empty());
}

// File 4914 `sh00` links `tm01` through sec2 0x3C. The reference census lists `tm01` as its own
// row, so the linked generator reports its own def id and not its parent's routine origin.
#[test]
fn census_lists_an_immediate_linked_generator_under_its_own_id() {
    let origin = RoutineOrigin {
        owner: Entity::PLACEHOLDER,
        target: None,
        gen_id: *b"sh00",
        routine: *b"main",
    };
    let mut parent = live(def(400.0, 50.0, 1), 1.0e9);
    parent.origin_routine = Some(origin);
    parent.def_directory = *b"it_p";
    let mut linked = parent.clone();
    linked.linked_id = Some(*b"tm01");
    let sim = ParticleSimulator {
        generators: vec![parent, linked],
        ..Default::default()
    };
    let ids: Vec<[u8; 4]> = sim.generator_census(None).iter().map(|r| r.id).collect();
    assert_eq!(ids.len(), 2);
    assert!(ids.contains(b"sh00") && ids.contains(b"tm01"));
}

#[test]
fn census_reports_the_distance_fade_the_draw_applies() {
    let mut d = def(400.0, 50.0, 1);
    d.draw_distance_near = Some(60.0);
    d.draw_distance_far = Some(100.0);
    let mut g = live(d, 1.0e9);
    for _ in 0..60 {
        advance(&mut g, 1.0);
    }
    let at = particle_world(&g, &g.particles[0]);
    let mut sim = ParticleSimulator {
        generators: vec![g],
        ..Default::default()
    };
    let element = |sim: &ParticleSimulator| sim.generator_census(None)[0].elements[0].clone();

    let before = element(&sim);
    assert_eq!(before.distance_alpha, None);
    assert_eq!(before.drawn, None);
    assert_eq!(before.fade_near_far, Some((60.0, 100.0)));

    for (distance, alpha, drawn) in [(50.0, 1.0, true), (80.0, 0.5, true), (100.0, 0.0, false)] {
        sim.camera_pos = Some(at + Vec3::new(distance, 0.0, 0.0));
        let e = element(&sim);
        let m = e.distance_alpha.expect("a camera is set");
        assert!((m - alpha).abs() < 1e-4, "{distance}: {m}");
        assert_eq!(e.drawn, Some(drawn), "{distance}");
        assert_eq!(e.fade_radius, 0.0);
    }

    sim.generators[0].def.draw_distance_near = None;
    sim.generators[0].def.draw_distance_far = None;
    let plain = element(&sim);
    assert_eq!(plain.distance_alpha, Some(1.0));
    assert_eq!(plain.fade_near_far, None);
}

#[test]
fn census_reports_projection_blend_and_vertex_alpha() {
    let mut d = def(400.0, 50.0, 1);
    d.zone_projected = true;
    d.ground_blend_word = Some(0x44);
    let mut g = live(d, 1.0e9);
    g.template.colors = vec![Vec4::ONE, Vec4::ZERO];
    advance(&mut g, 60.0);
    let sim = ParticleSimulator {
        generators: vec![g],
        ..Default::default()
    };
    let e = sim.generator_census(None)[0].elements[0].clone();
    assert!(e.projected);
    assert_eq!(e.blend, ffxi_dat::particle_gen::ParticleBlend::Blend);
    assert_eq!(e.vertex_alpha, Some((0.0, 1.0)));
}

/// Reference observation: each element's 0x27/0x28 offset is payload x its own age in frames.
fn uv_scroll_generator(payload: [f32; 2]) -> LiveGenerator {
    let mut d = def(400.0, 4.0, 1);
    d.uv_scroll = payload;
    live(d, 1.0e9)
}

#[test]
fn late_spawned_element_uv_starts_at_zero() {
    let mut g = uv_scroll_generator([-0.01, 0.0]);
    for _ in 0..40 {
        advance(&mut g, 1.0);
    }
    assert!(g.particles.len() > 2, "several elements spawned");
    let first = g.particles[0].uv;
    assert!(first.x < -0.2, "the first element has scrolled: {first}");
    let newest = g.particles.last().unwrap();
    assert!(
        newest.age_frames < 5.0 && newest.uv.x.abs() < 0.05 * 0.01 + 1e-6,
        "newest element age {} uv {}",
        newest.age_frames,
        newest.uv
    );
    assert!(newest.uv.x.abs() < first.x.abs());
}

#[test]
fn census_uv_equals_payload_times_age_frames() {
    // Blink g000 scrolls -0.01 per frame; g001 to g003 scroll -0.05 per frame, U only.
    for rate in [-0.01f32, -0.05] {
        let mut g = uv_scroll_generator([rate, 0.0]);
        for _ in 0..90 {
            advance(&mut g, 1.0);
        }
        let sim = ParticleSimulator {
            generators: vec![g],
            ..Default::default()
        };
        let elements = &sim.generator_census(None)[0].elements;
        assert!(elements.len() > 3);
        for e in elements {
            assert!(
                (e.uv.x - rate * e.age_frames).abs() < 1e-3,
                "rate {rate} age {} uv {}",
                e.age_frames,
                e.uv.x
            );
            assert_eq!(e.uv.y, 0.0);
        }
    }
}

#[test]
fn census_element_scale_includes_model_fit_and_reports_parent_scale() {
    let mut g = zone_generator(b"ele_", b"ele0", 120);
    g.model_fit = Vec3::new(2.0, 1.0, 0.5);
    g.entity_world = GlobalTransform::from(Transform::from_scale(Vec3::splat(3.0)));
    let draw = particle_draw(&g, &g.particles[0], &CelestialClock::default());
    let z = depth_scale(&g, is_axial_camera_billboard(&g), &draw);
    let expected = draw.scale.extend(z) * g.model_fit;
    let factor = draw.factor_rgb.extend(draw.factor_alpha);
    let sim = ParticleSimulator {
        generators: vec![g],
        ..Default::default()
    };
    let row = &sim.generator_census(Some(*b"ele0"))[0];
    let e = row
        .elements
        .iter()
        .find(|e| e.index == 0)
        .expect("element 0");
    assert!((e.scale - expected).length() < 1e-5);
    assert!((e.parent_scale - Vec3::splat(3.0)).length() < 1e-5);
    assert_eq!(e.factor, factor);
}

/// A screen billboard keeps the DAT-frame template axes in the view basis at every camera pitch,
/// like the reference draw-log matrices: view x right, y down, z toward the viewer.
#[test]
fn census_axes_of_a_screen_billboard_follow_the_camera() {
    let mut g = live(def(400.0, 4.0, 1), 1.0e9);
    g.vel_basis = Vec3::new(1.0, -1.0, -1.0);
    for _ in 0..10 {
        advance(&mut g, 1.0);
    }
    let mut sim = ParticleSimulator {
        generators: vec![g],
        ..Default::default()
    };
    let element = |sim: &ParticleSimulator| sim.generator_census(None)[0].elements[0].clone();
    assert_eq!(element(&sim).view_axes, None);

    for pitch in [0.0f32, -0.31] {
        let cam_rot = Quat::from_euler(EulerRot::YXZ, 0.7, pitch, 0.0);
        sim.camera_pos = Some(Vec3::new(5.0, 2.0, 9.0));
        sim.camera_rot = Some(cam_rot);
        let e = element(&sim);
        let view = e.view_axes.expect("a camera is set");
        let expected = [
            Vec3::new(e.scale.x, 0.0, 0.0),
            Vec3::new(0.0, -e.scale.y, 0.0),
            Vec3::new(0.0, 0.0, -e.scale.z),
        ];
        for (got, want) in view.iter().zip(expected) {
            assert!(got.distance(want) < 1e-4, "pitch {pitch}: {got} vs {want}");
        }
        for ((world, view), want) in e.world_axes.iter().zip(view).zip(expected) {
            let bevy = cam_rot * view;
            assert!(
                world.distance(Vec3::new(bevy.x, -bevy.y, -bevy.z)) < 1e-4,
                "pitch {pitch}: {world} for {want}"
            );
        }
    }
}

/// Reference Shell III `mah3` (docs/point-list-spawn-observations-20261222.json): the drawn X axis
/// of a screen billboard with a DAT roll points toward cos(right) - sin(up), and Y toward
/// -sin(right) - cos(up), whether or not an actor root carries the element.
#[test]
fn a_rolled_screen_billboard_turns_clockwise_on_screen() {
    const ROLL: f32 = 0.7;
    let (sin, cos) = ROLL.sin_cos();
    let cam_rot = Quat::from_euler(EulerRot::YXZ, 0.7, -0.31, 0.0);
    for actor_local in [false, true] {
        let mut d = def(400.0, 4.0, 1);
        d.init_rotation = [0.0, 0.0, ROLL];
        d.init_scale = [1.0; 3];
        let mut g = live(d, 1.0e9);
        g.actor_local = actor_local;
        g.vel_basis = if actor_local {
            g.entity_world = GlobalTransform::from(
                Transform::from_rotation(Quat::from_rotation_y(1.1))
                    .with_scale(WORLD_PARTICLE_VEL_BASIS),
            );
            Vec3::ONE
        } else {
            WORLD_PARTICLE_VEL_BASIS
        };
        advance(&mut g, 5.0);
        let sim = ParticleSimulator {
            generators: vec![g],
            camera_pos: Some(Vec3::new(5.0, 2.0, 9.0)),
            camera_rot: Some(cam_rot),
            ..Default::default()
        };
        let view = sim.generator_census(None)[0].elements[0]
            .view_axes
            .expect("a camera is set");
        for (got, want) in view
            .iter()
            .zip([Vec3::new(cos, -sin, 0.0), Vec3::new(-sin, -cos, 0.0)])
        {
            assert!(
                got.distance(want) < 1e-4,
                "actor_local {actor_local}: {got} vs {want}"
            );
        }
    }
}
