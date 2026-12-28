//! The frame a child generator takes from its parent. Expected offsets are
//! reference census readings (docs/point-list-spawn-observations-20261222.json, child_frames).

use super::*;
use std::f32::consts::{FRAC_PI_2, PI};

const PARENT_AT: Vec3 = Vec3::new(3.0, 5.0, -7.0);
const TOLERANCE: f32 = 1e-4;

/// Draws one child element at DAT point `point` under a parent element with Euler `rotation` and
/// `scale`, for a caster at DAT heading `heading`. Returns its DAT-frame offset from the parent.
fn drawn_offset(
    placement: ChildPlacement,
    heading: f32,
    camera: Quat,
    rotation: Vec3,
    scale: Vec3,
    point: [f32; 3],
) -> Vec3 {
    let mut parent = live(def(60.0, 1.0, 0), f32::MAX);
    parent.vel_basis = WORLD_PARTICLE_VEL_BASIS;
    parent.origin = PARENT_AT;
    parent.frame_rot = Quat::from_rotation_y(-heading);
    parent.cam_view = camera;
    parent.def.init_velocity = [0.0; 3];
    emit(&mut parent, 60.0);
    let element = &mut parent.particles[0];
    element.rotation = rotation;
    element.scale = scale.truncate();
    element.scale_z = scale.z;

    let mut child = live(def(60.0, 1.0, 0), f32::MAX);
    child.vel_basis = WORLD_PARTICLE_VEL_BASIS;
    child.def.init_velocity = [0.0; 3];
    // The child's own attach frame turns with the caster too, and must not be read.
    child.frame_rot = parent.frame_rot;
    child.child_placement = placement;
    child.parent = Some((0, parent.particles[0].id));
    child.tracks.spawn_points = Some(vec![point].into());
    child.def.point_spawn = Some(ffxi_dat::particle_gen::PointSpawn {
        list: *b"ring",
        pick: PointPick::Counted,
        camera_frame: false,
    });
    let mut sim = ParticleSimulator {
        generators: vec![parent, child],
        ..default()
    };
    refresh_child(&mut sim, 1, 0.0);
    emit(&mut sim.generators[1], 60.0);
    let child = &sim.generators[1];
    (particle_world(child, &child.particles[0]) - PARENT_AT) * WORLD_PARTICLE_VEL_BASIS
}

// Clarion Call's `ahm0`: half-turned parent of scale 2.219, caster at heading 90 degrees.
#[test]
fn an_element_child_scales_with_the_parent_and_turns_with_the_caster() {
    let at = |heading: f32| {
        drawn_offset(
            ChildPlacement::Element,
            heading,
            Quat::IDENTITY,
            Vec3::new(0.0, PI, 0.0),
            Vec3::new(2.219, 1.0, 2.219),
            [0.5, 0.0, 0.0],
        )
    };
    let turned = at(FRAC_PI_2);
    assert!(
        turned.distance(Vec3::new(0.0, 0.0, 1.1095)) < TOLERANCE,
        "{turned}"
    );
    let ahead = at(0.0);
    assert!(
        ahead.distance(Vec3::new(-1.1095, 0.0, 0.0)) < TOLERANCE,
        "{ahead}"
    );
}

// Blaze Spikes' `g001` at heading 90 degrees: the parent `g007` spins about the vertical axis.
#[test]
fn an_element_child_spins_with_the_parent() {
    let spin = 1.2912;
    let offset = drawn_offset(
        ChildPlacement::Element,
        FRAC_PI_2,
        Quat::IDENTITY,
        Vec3::new(0.0, PI - spin, 0.0),
        Vec3::new(0.86, 0.86, 2.0),
        [0.5, 0.0, 0.0],
    );
    let expected = 0.43 * Vec3::new(-0.961, 0.0, 0.276);
    assert!(offset.distance(expected) < 1e-3, "{offset} {expected}");
}

// Shell III's `mah2`: the points stay in the screen plane for any caster heading.
#[test]
fn a_view_child_lies_in_the_screen_plane_whatever_the_caster_heading() {
    let roll = 0.4_f32;
    for camera in [
        Quat::IDENTITY,
        Quat::from_euler(EulerRot::YXZ, -FRAC_PI_2, -0.5, 0.0),
    ] {
        for heading in [0.0, FRAC_PI_2] {
            let offset = drawn_offset(
                ChildPlacement::ElementInView,
                heading,
                camera,
                Vec3::new(0.0, 0.0, roll),
                Vec3::new(0.5, 0.5, 1.0),
                [1.0, 0.0, 0.0],
            );
            let screen = camera.inverse() * (offset * WORLD_PARTICLE_VEL_BASIS);
            let expected = 0.5 * Vec3::new(roll.cos(), roll.sin(), 0.0);
            assert!(screen.distance(expected) < TOLERANCE, "{screen}");
        }
    }
}

/// A parent moving along DAT +X with one 0x44 + 0x45 child binding, driven by the tick.
fn moving_parent(child: ParticleGeneratorDef, placement: ChildPlacement) -> ParticleSimulator {
    let mut parent = live(def(60.0, 1.0e9, 0), f32::MAX);
    parent.vel_basis = WORLD_PARTICLE_VEL_BASIS;
    parent.origin = PARENT_AT;
    parent.def.init_velocity = [0.1, 0.0, 0.0];
    parent.def.position_updater = true;
    parent.emit_accum = parent.def.frames_per_emission;
    let mut factory = child_factory(false);
    factory.placement = placement;
    let ChildPayload::Draw(draw) = &mut factory.payload else {
        panic!("a drawn child");
    };
    draw.def = child;
    parent.child_factories.push(factory);
    ParticleSimulator {
        generators: vec![parent],
        ..default()
    }
}

fn child_offsets(world: &World) -> Vec<Vec3> {
    let sim = world.resource::<ParticleSimulator>();
    let child = &sim.generators[1];
    child
        .particles
        .iter()
        .map(|p| (particle_world(child, p) - PARENT_AT) * WORLD_PARTICLE_VEL_BASIS)
        .collect()
}

// The casting-hand stars `gn21` to `gn23`: each star stays where it was born while its parent
// moves on. The first one is born with the parent, and the parent's birth update bears the next.
#[test]
fn a_position_copying_child_leaves_a_trail_from_its_own_base() {
    const BASE: [f32; 3] = [0.0, 0.1, 0.0];
    const TICK: f32 = 2.0;
    let mut child = def(60.0, TICK, 0);
    child.resource_scope = ffxi_dat::particle_gen::ParticleResourceScope::Ordinary;
    child.init_velocity = [0.0; 3];
    child.base_position = BASE;
    child.parent_position_copy = true;
    let mut world = child_test_world(moving_parent(child, ChildPlacement::Generator));
    let expected = |n: usize| -> Vec<Vec3> {
        (0..n)
            .map(|i| Vec3::from_array(BASE) + Vec3::X * 0.1 * TICK * i as f32)
            .collect()
    };
    for ticks in 1..=4 {
        tick_world(&mut world, TICK / ROUTINE_FPS);
        let offsets = child_offsets(&world);
        assert_eq!(offsets.len(), ticks + 1);
        for (offset, expected) in offsets.iter().zip(expected(ticks + 1)) {
            assert!(offset.distance(expected) < 1e-3, "{offset} {expected}");
        }
    }
}

// Shell III `mah2`: the drawn child sits where its parent element was one reference tick earlier.
#[test]
fn an_element_child_draws_one_reference_tick_late() {
    let mut child = def(60.0, 1.0e9, 0);
    child.init_velocity = [0.0; 3];
    child.base_position = [0.0; 3];
    let mut world = child_test_world(moving_parent(child, ChildPlacement::Element));
    for delta in [2.0, 2.0, 1.0, 1.0, 0.5, 1.5, 4.0] {
        tick_world(&mut world, delta / ROUTINE_FPS);
        let offset = child_offsets(&world)[0];
        let age = world.resource::<ParticleSimulator>().generators[0].particles[0].age_frames;
        let expected = Vec3::X * 0.1 * (age - 2.0).max(0.0);
        assert!(offset.distance(expected) < 1e-3, "{offset} at age {age}");
    }
}

/// The bursts that a child of period 58 gives while its parent element lives 60 frames, over
/// updates of `steps` frames each.
fn bursts_of_an_overlapping_child(steps: &[f32]) -> u32 {
    const PERIOD: f32 = 58.0;
    let mut child = def(60.0, PERIOD, 0);
    child.resource_scope = ffxi_dat::particle_gen::ParticleResourceScope::Ordinary;
    let mut world = child_test_world(moving_parent(child, ChildPlacement::Element));
    let mut bursts = 0;
    for step in steps {
        tick_world(&mut world, step / ROUTINE_FPS);
        let sim = world.resource::<ParticleSimulator>();
        bursts = sim.generators.get(1).map_or(bursts, |g| g.elements_emitted);
    }
    bursts
}

// The second burst is due 2 frames before the parent element ends. A stalled frame inside the
// parent's life, and one that steps over the burst and the end together, both keep it.
#[test]
fn a_burst_due_just_before_the_parents_end_survives_long_frames() {
    let steady = [2.0_f32; 35];
    let stalled: Vec<f32> = [[2.0_f32; 9].as_slice(), &[14.0], &[2.0; 20]].concat();
    let over_the_end: Vec<f32> = [[2.0_f32; 28].as_slice(), &[6.0], &[2.0; 3]].concat();
    for steps in [steady.as_slice(), &stalled, &over_the_end] {
        assert_eq!(bursts_of_an_overlapping_child(steps), 2, "{steps:?}");
    }
}
