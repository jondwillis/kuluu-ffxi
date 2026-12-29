//! Where depth-sorted elements sort
//! (docs/particle-depth-key-origin-static-read-implement-2d89-w80-20261228.json).

use super::*;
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
