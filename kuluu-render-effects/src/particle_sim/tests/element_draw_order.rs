//! Where depth-sorted elements sort
//! (docs/particle-depth-key-origin-static-read-implement-2d89-w80-20261228.json), and which of them
//! share a draw
//! (docs/particle-sprite-draw-turns-implement-2d89-w128-20261228.json).

use super::*;
use ffxi_dat::particle_gen::ParticleBlend;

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
    g.view_depth_axis = Some((VIEW.pos, VIEW.rot * Vec3::NEG_Z));
    rebuild_mesh(g, VIEW, &clock, &mut first);
    let later = element_draws::split(g, VIEW, &clock, &mut first);
    std::iter::once(first).chain(later).collect()
}

fn plan(generators: &mut [LiveGenerator], cam: CameraView, cot_half_fov: Option<f32>) {
    let all: Vec<usize> = (0..generators.len()).collect();
    let view = draw_runs::RunView { cam, cot_half_fov };
    draw_runs::plan(generators, &all, Some(view), &CelestialClock::default());
}

fn view_depth(cam: CameraView, world: Vec3) -> f32 {
    -(cam.rot.inverse() * (world - cam.pos)).z
}

/// The number of draws of `g` in the current plan.
fn draw_count(g: &LiveGenerator) -> usize {
    g.element_draws.runs.len().max(1)
}

/// `(generator, element)` for each sprite, in the order of the emitted sort keys. Checks that no
/// two draws share a key.
fn drawn_order(generators: &[LiveGenerator], cam: CameraView) -> Vec<(usize, usize)> {
    let mut draws = Vec::new();
    for (index, g) in generators.iter().enumerate() {
        let runs = &g.element_draws.runs;
        assert_eq!(g.element_draws.turns.len(), draw_count(g));
        for (draw, point) in g.element_draws.turns.iter().enumerate() {
            let elements = runs.get(draw).cloned().unwrap_or_else(|| {
                let mut all: Vec<usize> = (0..g.particles.len()).collect();
                all.sort_by(|&a, &b| by_reference_rule(g, a, g, b, cam));
                all
            });
            draws.push((point.tie - view_depth(cam, point.at), index, elements));
        }
    }
    draws.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(draws.windows(2).all(|pair| pair[0].0 < pair[1].0));
    draws
        .into_iter()
        .flat_map(|(_, index, elements)| elements.into_iter().map(move |e| (index, e)))
        .collect()
}

/// The largest view depth first, and the newest of equal depths first.
fn by_reference_rule(
    a: &LiveGenerator,
    a_element: usize,
    b: &LiveGenerator,
    b_element: usize,
    cam: CameraView,
) -> std::cmp::Ordering {
    let (p, q) = (&a.particles[a_element], &b.particles[b_element]);
    view_depth(cam, q.pos)
        .total_cmp(&view_depth(cam, p.pos))
        .then(q.birth_order.cmp(&p.birth_order))
}

/// The order of one draw for each sprite.
fn reference_order(generators: &[LiveGenerator], cam: CameraView) -> Vec<(usize, usize)> {
    let mut order: Vec<(usize, usize)> = generators
        .iter()
        .enumerate()
        .flat_map(|(index, g)| (0..g.particles.len()).map(move |element| (index, element)))
        .collect();
    order.sort_by(|a, b| by_reference_rule(&generators[a.0], a.1, &generators[b.0], b.1, cam));
    order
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
fn each_run_of_a_mesh_generator_gets_its_own_mesh() {
    let mut world = World::new();
    let mut hks2 = column(&mut world, &[15.3, 15.2, 15.1]);
    hks2.def.blend = ParticleBlend::Additive;
    let mut hks1 = column(&mut world, &[15.25, 15.15]);
    hks1.def.blend = ParticleBlend::Blend;
    let mut pair = [hks2, hks1];
    plan(&mut pair, VIEW, None);
    let meshes = build(&mut pair[0]);
    assert_eq!(meshes.len(), 3);
    for (mesh, origin) in meshes.iter().zip(origins(&pair[0])) {
        assert_eq!(mesh.count_vertices(), 3);
        assert_eq!(indices_of(mesh), [0, 1, 2]);
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|values| values.as_float3())
            .expect("positions");
        assert!(Vec3::from_array(positions[0]).distance(origin) < 1e-3);
    }
}

fn indices_of(mesh: &Mesh) -> Vec<u32> {
    match mesh.indices() {
        Some(Indices::U32(indices)) => indices.clone(),
        _ => panic!("u32 indices"),
    }
}

// The beam of Stellar Fulcrum event 17: `hks1` darkens the `hks2` layers behind it and lies under
// the nearer ones.
#[test]
fn elements_of_two_generators_draw_in_turns_by_depth() {
    let mut world = World::new();
    let mut hks1 = column(&mut world, &[15.10, 14.97]);
    hks1.def.blend = ParticleBlend::Blend;
    let mut hks2 = column(&mut world, &[15.35, 15.00]);
    hks2.def.blend = ParticleBlend::Additive;
    let mut pair = [hks1, hks2];
    plan(&mut pair, VIEW, None);
    assert_eq!(drawn_order(&pair, VIEW), [(1, 0), (0, 0), (1, 1), (0, 1)]);
}

#[test]
fn a_lone_covering_generator_draws_its_far_and_new_elements_first() {
    let mut world = World::new();
    let mut smoke = sprites(
        &mut world,
        SOURCE_ALPHA,
        &[[0.0, 0.0, 4.0], [0.0, 0.0, 5.0], [0.0, 0.1, 4.0]],
    );
    let meshes = build(&mut smoke);
    assert_eq!(meshes.len(), 1);
    assert_eq!(indices_of(&meshes[0]), [3, 4, 5, 6, 7, 8, 0, 1, 2]);
}

#[test]
fn a_lone_generator_keeps_one_draw_and_a_pinned_generator_has_no_point() {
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

fn draw_counts(generators: &mut [LiveGenerator]) -> Vec<usize> {
    plan(generators, VIEW, None);
    generators.iter().map(draw_count).collect()
}

fn burst(world: &mut World) -> [LiveGenerator; 2] {
    let fire = [&FIRE_BEHIND_THE_SMOKE[..], &FIRE_BEFORE_THE_SMOKE[..]].concat();
    [
        sprites(world, ADDITIVE, &fire),
        sprites(world, SOURCE_ALPHA, &SMOKE),
    ]
}

/// `count` places in one small volume, spread by a fixed rule.
fn scattered(seed: usize, count: usize) -> Vec<[f32; 3]> {
    (0..count)
        .map(|i| {
            let part = |step: usize| ((i * step + seed) % 101) as f32 / 101.0;
            [part(37) * 0.5, part(53) * 0.5, 4.0 + part(71)]
        })
        .collect()
}

#[test]
fn three_draws_give_the_order_of_the_39_burst_sprites() {
    let mut world = World::new();
    let mut generators = burst(&mut world);
    assert_eq!(draw_counts(&mut generators), [2, 1]);
    let order = drawn_order(&generators, VIEW);
    assert_eq!(order.len(), 39);
    assert_eq!(order, reference_order(&generators, VIEW));
    let logged = [
        vec![0; FIRE_BEHIND_THE_SMOKE.len()],
        vec![1; SMOKE.len()],
        vec![0; FIRE_BEFORE_THE_SMOKE.len()],
    ]
    .concat();
    let owners: Vec<usize> = order.into_iter().map(|(index, _)| index).collect();
    assert_eq!(owners, logged);
}

#[test]
fn runs_keep_the_reference_order_of_every_pair_that_can_show_it() {
    let mut world = World::new();
    let mut generators = [
        sprites(&mut world, ADDITIVE, &scattered(3, 30)),
        sprites(&mut world, ADDITIVE, &scattered(19, 30)),
        sprites(&mut world, SOURCE_ALPHA, &scattered(58, 30)),
    ];
    let counts = draw_counts(&mut generators);
    assert!(counts.iter().sum::<usize>() < 90, "{counts:?}");
    let drawn = drawn_order(&generators, VIEW);
    let expected = reference_order(&generators, VIEW);
    for additive in [0, 1] {
        let pair = |order: &[(usize, usize)]| -> Vec<(usize, usize)> {
            let of_pair = |&(index, _): &(usize, usize)| index == additive || index == 2;
            order.iter().copied().filter(of_pair).collect()
        };
        assert_eq!(pair(&drawn), pair(&expected));
    }
}

#[test]
fn birth_decides_equal_depths_only() {
    let mut world = World::new();
    // The older sprite of each generator is farther by less than one key step.
    let places = [[0.0, 0.0, 4.0001], [0.0, 0.0, 4.0], [0.0, 0.0, 4.0]];
    let mut generators = [
        sprites(&mut world, SOURCE_ALPHA, &places),
        sprites(&mut world, SOURCE_ALPHA, &places),
    ];
    plan(&mut generators, VIEW, None);
    let order = drawn_order(&generators, VIEW);
    assert_eq!(order, [(1, 0), (0, 0), (1, 2), (1, 1), (0, 2), (0, 1)]);
}

#[test]
fn a_turned_and_moved_camera_finds_the_same_runs() {
    let mut world = World::new();
    let mut generators = burst(&mut world);
    let cam = CameraView {
        rot: Quat::from_euler(EulerRot::YXZ, 2.1, -0.4, 0.0),
        pos: Vec3::new(40.0, 5.0, -30.0),
    };
    for p in generators.iter_mut().flat_map(|g| &mut g.particles) {
        p.pos = cam.pos + cam.rot * p.pos;
    }
    plan(&mut generators, cam, None);
    let counts: Vec<usize> = generators.iter().map(draw_count).collect();
    assert_eq!(counts, [2, 1]);
    assert_eq!(
        drawn_order(&generators, cam),
        reference_order(&generators, cam)
    );
}

#[test]
fn the_draw_limit_keeps_the_nearest_runs() {
    const EACH: usize = 400;
    let mut world = World::new();
    let row = |offset: f32| -> Vec<[f32; 3]> {
        (0..EACH)
            .map(|i| [0.0, 0.0, 4.0 + i as f32 * 0.01 + offset])
            .collect()
    };
    let mut generators = [
        sprites(&mut world, ADDITIVE, &row(0.0)),
        sprites(&mut world, SOURCE_ALPHA, &row(0.005)),
    ];
    let total: usize = draw_counts(&mut generators).iter().sum();
    assert_eq!(total, generators.len() + draw_runs::MAX_ADDED_DRAWS);
    let nearest = draw_runs::MAX_ADDED_DRAWS;
    let drawn = drawn_order(&generators, VIEW);
    let expected = reference_order(&generators, VIEW);
    assert_eq!(drawn.len(), 2 * EACH);
    assert_eq!(drawn[2 * EACH - nearest..], expected[2 * EACH - nearest..]);
}

#[test]
fn small_sprites_keep_one_draw_and_the_size_limit_holds_a_running_split() {
    let mut world = World::new();
    let mut generators = burst(&mut world);
    // The nearest sprites of the two generators lie about 4 yalms away.
    let mut counts_at = |part: f32| {
        for g in &mut generators {
            g.bound_radius = draw_runs::MIN_VIEW_PART * part * 4.0;
        }
        plan(&mut generators, VIEW, Some(1.0));
        generators.iter().map(draw_count).collect::<Vec<_>>()
    };
    assert_eq!(counts_at(0.9), [1, 1]);
    assert_eq!(counts_at(1.2), [2, 1]);
    assert_eq!(counts_at(0.9), [2, 1]);
    assert_eq!(counts_at(0.5), [1, 1]);
    assert_eq!(counts_at(0.9), [1, 1]);
}

#[test]
fn a_constant_key_sheet_parts_the_sprites_on_both_sides_of_its_key() {
    let mut world = World::new();
    let ring = [[0.0, 0.0, 11.0], [0.0, 0.0, 10.5], [0.0, 0.0, 9.0]];
    let mut sheet = sprites(&mut world, SOURCE_ALPHA, &[[0.0, 0.0, 30.0]]);
    sheet.def.draw_priority = DrawPriority::Pinned;
    sheet.def.sort_offset = 10.0;
    let mut generators = [sprites(&mut world, ADDITIVE, &ring), sheet];
    plan(&mut generators, VIEW, None);
    let draws = &generators[0].element_draws;
    assert_eq!(draws.runs, [vec![0, 1], vec![2]]);
    let distance = |point: &SortPoint| point.tie - view_depth(VIEW, point.at);
    assert!(distance(&draws.turns[0]) < -10.0 && distance(&draws.turns[1]) > -10.0);
    assert!(generators[1].element_draws.turns.is_empty());
}

#[test]
fn sprites_keep_one_draw_when_their_order_cannot_show() {
    let mut world = World::new();
    let near = [[0.0, 0.0, 4.0], [0.0, 0.1, 4.4]];
    let inside = [[0.0, 0.0, 4.1], [0.0, 0.1, 4.2]];
    let behind = [[0.0, 0.0, 6.0], [0.0, 0.1, 6.4]];
    let beside = [[9.0, 0.0, 4.1], [9.0, 0.1, 4.2]];
    for (blend, places, first) in [
        (SOURCE_ALPHA, inside, 2),
        (ADDITIVE, inside, 1),
        (SOURCE_ALPHA, behind, 1),
        (SOURCE_ALPHA, beside, 1),
    ] {
        let mut pair = [
            sprites(&mut world, ADDITIVE, &near),
            sprites(&mut world, blend, &places),
        ];
        assert_eq!(draw_counts(&mut pair), [first, 1], "{blend:?} {places:?}");
    }
}

#[test]
fn the_frame_systems_add_and_remove_the_draws_of_a_split() {
    let mut world = child_test_world(ParticleSimulator::default());
    world.spawn((OperatorCamera, GlobalTransform::IDENTITY));
    let mut generators = burst(&mut world);
    for g in &mut generators {
        g.mesh = world.resource_mut::<Assets<Mesh>>().add(empty_mesh());
        world.entity_mut(g.entity).insert((
            Mesh3d(g.mesh.clone()),
            MeshMaterial3d::<FfxiParticleMaterial>(Handle::default()),
            GlobalTransform::IDENTITY,
            Visibility::Inherited,
        ));
    }
    let [fire, smoke] = [&generators[0], &generators[1]].map(|g| g.entity);
    world
        .resource_mut::<ParticleSimulator>()
        .generators
        .extend(generators);
    let mut schedule = Schedule::default();
    schedule.add_systems((sync_particle_meshes, attach_particle_element_draws).chain());
    let vertices = |world: &World, entity: Entity| {
        let mesh = world.get::<Mesh3d>(entity).unwrap();
        world
            .resource::<Assets<Mesh>>()
            .get(&mesh.0)
            .unwrap()
            .count_vertices()
    };

    schedule.run(&mut world);
    let children: &[Entity] = world.get::<Children>(fire).unwrap();
    let children = children.to_vec();
    assert_eq!(children.len(), 1);
    assert!(world.get::<Children>(smoke).is_none());
    assert_eq!(vertices(&world, fire), 3 * FIRE_BEHIND_THE_SMOKE.len());
    assert_eq!(
        vertices(&world, children[0]),
        3 * FIRE_BEFORE_THE_SMOKE.len()
    );
    let sorted = |world: &World| {
        world
            .resource::<ParticleSimulator>()
            .depth_sort_points()
            .count()
    };
    assert_eq!(sorted(&world), 3);

    world
        .resource_mut::<ParticleSimulator>()
        .generators
        .truncate(1);
    schedule.run(&mut world);
    assert!(world.get_entity(children[0]).is_err());
    let all = FIRE_BEHIND_THE_SMOKE.len() + FIRE_BEFORE_THE_SMOKE.len();
    assert_eq!(vertices(&world, fire), 3 * all);
    assert_eq!(sorted(&world), 1);
}
