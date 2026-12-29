//! Where depth-sorted elements sort
//! (docs/particle-depth-key-origin-static-read-implement-2d89-w80-20261228.json), and which sprite
//! generators draw their elements one by one
//! (docs/particle-sprite-draw-turns-implement-2d89-w128-20261228.json).

use super::*;
use ffxi_dat::particle_gen::ParticleBlend;
use std::collections::HashMap;

const VIEW: CameraView = CameraView {
    rot: Quat::IDENTITY,
    pos: Vec3::ZERO,
};
/// How high the test column stands above its origin.
const COLUMN_HEIGHT: f32 = 700.0;

/// A generator whose mesh stands on its origin, with one element at each view depth, oldest first.
fn column(world: &mut World, depths: &[f32]) -> LiveGenerator {
    let mut g = live(def(1000.0, 1.0, 1), f32::MAX);
    g.entity = world.spawn_empty().id();
    g.template.positions = vec![
        Vec3::ZERO,
        Vec3::X,
        Vec3::new(0.0, COLUMN_HEIGHT, -COLUMN_HEIGHT),
    ];
    for &depth in depths {
        emit(&mut g, 1000.0);
        let p = g.particles.last_mut().unwrap();
        p.pos = Vec3::NEG_Z * depth;
        p.scale = Vec2::ONE;
    }
    g
}

/// Rebuilds `g` as `sync_particle_meshes` does and returns the mesh of each draw.
fn build(g: &mut LiveGenerator) -> Vec<Mesh> {
    let clock = CelestialClock::default();
    let mut first = empty_mesh();
    rebuild_mesh(g, VIEW, &clock, &mut first);
    let later = element_draws::split(g, VIEW, &clock, &mut first);
    std::iter::once(first).chain(later).collect()
}

fn origins(g: &LiveGenerator) -> Vec<Vec3> {
    let clock = CelestialClock::default();
    g.particles
        .iter()
        .map(|p| {
            g.entity_world
                .transform_point(particle_draw(g, p, &clock).world)
        })
        .collect()
}

#[test]
fn a_column_sorts_at_its_origin_and_not_at_the_centre_of_its_mesh() {
    let mut world = World::new();
    let mut g = column(&mut world, &[15.0]);
    assert_eq!(build(&mut g).len(), 1);
    let expected = origins(&g)[0];
    let mut sim = ParticleSimulator::default();
    sim.generators.push(g);
    let points: Vec<_> = sim.depth_sort_points().collect();
    assert_eq!(points.len(), 1);
    assert!(points[0].1.at.distance(expected) < 1e-4);
}

#[test]
fn each_element_of_a_mesh_generator_gets_its_own_mesh_and_point() {
    let mut world = World::new();
    let mut g = column(&mut world, &[15.3, 15.2, 15.1]);
    let meshes = build(&mut g);
    assert_eq!(meshes.len(), 3);
    for (mesh, origin) in meshes.iter().zip(origins(&g)) {
        assert_eq!(mesh.count_vertices(), 3);
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("u32 indices");
        };
        assert_eq!(indices, &[0, 1, 2]);
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|values| values.as_float3())
            .expect("positions");
        assert!(Vec3::from_array(positions[0]).distance(origin) < 1e-3);
    }
}

// The beam of Stellar Fulcrum event 17: `hks1` darkens the `hks2` layers behind it and lies under
// the nearer ones.
#[test]
fn elements_of_two_generators_draw_in_turns_by_depth() {
    let mut world = World::new();
    let mut sim = ParticleSimulator::default();
    let mut names = HashMap::new();
    for (name, depths) in [("hks1", &[15.10, 14.97][..]), ("hks2", &[15.35, 15.00][..])] {
        let mut g = column(&mut world, depths);
        let later = build(&mut g).len() - 1;
        names.insert(g.entity, name);
        for _ in 0..later {
            let child = world.spawn_empty().id();
            names.insert(child, name);
            g.element_draws.attach(child);
        }
        sim.generators.push(g);
    }
    let mut drawn: Vec<_> = sim
        .depth_sort_points()
        .map(|(entity, point)| (names[&entity], point.at.z + point.tie))
        .collect();
    drawn.sort_by(|a, b| a.1.total_cmp(&b.1));
    let order: Vec<_> = drawn.into_iter().map(|(name, _)| name).collect();
    assert_eq!(order, ["hks2", "hks1", "hks2", "hks1"]);
}

#[test]
fn the_newer_of_two_elements_at_one_depth_draws_first() {
    let mut world = World::new();
    let mut g = column(&mut world, &[15.0, 15.0]);
    build(&mut g);
    g.element_draws.attach(world.spawn_empty().id());
    let mut sim = ParticleSimulator::default();
    sim.generators.push(g);
    let ties: Vec<_> = sim.depth_sort_points().map(|(_, p)| p.tie).collect();
    assert!(ties[1] < ties[0]);
}

#[test]
fn a_spray_keeps_one_draw_and_a_pinned_generator_has_no_point() {
    let mut world = World::new();
    let mut spray = column(&mut world, &[15.0; 40]);
    assert_eq!(build(&mut spray).len(), 1);
    let mut pinned = column(&mut world, &[15.0, 16.0]);
    pinned.def.draw_priority = DrawPriority::Pinned;
    assert_eq!(build(&mut pinned).len(), 1);
    let (spray_entity, mut sim) = (spray.entity, ParticleSimulator::default());
    sim.generators.extend([spray, pinned]);
    let entities: Vec<_> = sim.depth_sort_points().map(|(entity, _)| entity).collect();
    assert_eq!(entities, [spray_entity]);
}

/// One frame of the Red Lotus Blade burst in the reference draw log, in the logged draw order.
/// Each entry is an element origin in view space: right, up and depth.
/// Reference observation: `docs/particle-sprite-draw-turns-implement-2d89-w128-20261228.json`.
const FIRE_BEHIND_THE_SMOKE: [[f32; 3]; 13] = [
    [-0.272, 0.333, 4.837],
    [-0.173, 0.311, 4.764],
    [-0.116, 0.069, 4.705],
    [0.226, 0.115, 4.69],
    [0.362, 0.599, 4.68],
    [0.128, 0.746, 4.622],
    [-0.406, 0.026, 4.557],
    [-0.365, 0.536, 4.531],
    [-0.132, -0.035, 4.53],
    [0.342, 0.115, 4.518],
    [-0.118, 0.758, 4.403],
    [0.337, 0.037, 4.355],
    [0.187, -0.095, 4.326],
];
const SMOKE: [[f32; 3]; 15] = [
    [0.0, 0.509, 4.23],
    [0.0, 0.532, 4.222],
    [0.0, 0.554, 4.214],
    [0.0, 0.574, 4.206],
    [0.0, 0.592, 4.199],
    [0.0, 0.609, 4.193],
    [0.0, 0.626, 4.187],
    [0.0, 0.641, 4.181],
    [0.0, 0.655, 4.176],
    [0.0, 0.668, 4.171],
    [0.0, 0.68, 4.166],
    [0.0, 0.692, 4.162],
    [0.0, 0.702, 4.158],
    [0.0, 0.712, 4.154],
    [0.0, 0.722, 4.151],
];
const FIRE_BEFORE_THE_SMOKE: [[f32; 3]; 11] = [
    [-0.061, -0.168, 4.148],
    [0.108, -0.148, 4.141],
    [-0.048, 0.074, 4.12],
    [0.119, -0.064, 4.109],
    [0.103, 0.415, 4.089],
    [0.064, 0.181, 4.058],
    [-0.085, 0.193, 4.021],
    [0.088, 0.206, 3.945],
    [0.031, 0.12, 3.944],
    [0.14, 0.329, 3.941],
    [0.056, 0.183, 3.872],
];
const ADDITIVE: (ParticleBlend, u8) = (ParticleBlend::Additive, 0x48);
const SOURCE_ALPHA: (ParticleBlend, u8) = (ParticleBlend::Blend, 0x44);

/// A sprite generator with one element at each view-space place.
fn sprites(
    world: &mut World,
    (blend, blend_byte): (ParticleBlend, u8),
    places: &[[f32; 3]],
) -> LiveGenerator {
    let mut g = column(world, &vec![1.0; places.len()]);
    g.def.mesh_kind = ParticleMeshKind::SpriteSheet;
    g.def.blend = blend;
    g.def.blend_byte = blend_byte;
    for (p, &[right, up, depth]) in g.particles.iter_mut().zip(places) {
        p.pos = Vec3::new(right, up, -depth);
    }
    g
}

/// The number of draws of each generator after [`element_draws::find_turns`].
fn draw_counts(generators: &mut [LiveGenerator]) -> Vec<usize> {
    element_draws::find_turns(generators, VIEW, &CelestialClock::default());
    generators.iter_mut().map(|g| build(g).len()).collect()
}

#[test]
fn a_third_of_the_fire_sprites_draw_after_the_last_smoke_sprite() {
    let mut world = World::new();
    let fire = [&FIRE_BEHIND_THE_SMOKE[..], &FIRE_BEFORE_THE_SMOKE[..]].concat();
    let mut generators = vec![
        sprites(&mut world, ADDITIVE, &fire),
        sprites(&mut world, SOURCE_ALPHA, &SMOKE),
    ];
    let names = ["fire", "smoke"];
    let counts = draw_counts(&mut generators);
    assert_eq!(counts, [fire.len(), SMOKE.len()]);

    let mut draws = HashMap::new();
    for ((g, name), count) in generators.iter_mut().zip(names).zip(counts) {
        draws.insert(g.entity, name);
        for _ in 1..count {
            let child = world.spawn_empty().id();
            draws.insert(child, name);
            g.element_draws.attach(child);
        }
    }
    let mut sim = ParticleSimulator::default();
    sim.generators.extend(generators);
    let mut drawn: Vec<_> = sim
        .depth_sort_points()
        .map(|(entity, point)| (draws[&entity], point.at.z + point.tie))
        .collect();
    drawn.sort_by(|a, b| a.1.total_cmp(&b.1));
    let order: Vec<_> = drawn.into_iter().map(|(name, _)| name).collect();
    let expected = [
        vec!["fire"; FIRE_BEHIND_THE_SMOKE.len()],
        vec!["smoke"; SMOKE.len()],
        vec!["fire"; FIRE_BEFORE_THE_SMOKE.len()],
    ]
    .concat();
    assert_eq!(order, expected);
}

#[test]
fn sprites_keep_one_draw_when_their_order_cannot_show() {
    let mut world = World::new();
    let near = [[0.0, 0.0, 4.0], [0.0, 0.1, 4.4]];
    let behind = [[0.0, 0.0, 6.0], [0.0, 0.1, 6.4]];
    let beside = [[9.0, 0.0, 4.0], [9.0, 0.1, 4.4]];
    for (blend, places) in [
        (ADDITIVE, near),
        (SOURCE_ALPHA, behind),
        (SOURCE_ALPHA, beside),
    ] {
        let mut pair = [
            sprites(&mut world, ADDITIVE, &near),
            sprites(&mut world, blend, &places),
        ];
        assert_eq!(draw_counts(&mut pair), [1, 1], "{blend:?} {places:?}");
    }
}

#[test]
fn sprites_join_into_one_draw_when_the_other_generator_leaves() {
    let mut world = World::new();
    let places = [[0.0, 0.0, 4.0], [0.0, 0.1, 4.4]];
    let mut pair = vec![
        sprites(&mut world, ADDITIVE, &places),
        sprites(&mut world, SOURCE_ALPHA, &places),
    ];
    assert_eq!(draw_counts(&mut pair), [2, 2]);
    assert!(!pair[0].element_draws.needs_split());
    pair.pop();
    element_draws::find_turns(&mut pair, VIEW, &CelestialClock::default());
    assert!(pair[0].element_draws.needs_split());
    assert_eq!(build(&mut pair[0]).len(), 1);
}
