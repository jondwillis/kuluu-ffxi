//! The distortion-model ring class
//! (docs/distortion-ring-ge34-contract-implement-6f5f-w49-20261214.json).

use super::*;
use ffxi_dat::particle_gen::RingSetup;
use kuluu_render_gfx::distortion_ring::{DistortionRingDraws, RingElementKind};

// The Blizzaga ring eis3/ge34 as DAT file 0 ships it.
const GE34: RingSetup = RingSetup {
    radii: [0.5, 1.0, 2.0, 0.0],
    colors: [
        [0x00, 0x00, 0x80, 0x00],
        [0x80, 0x4a, 0x7b, 0x80],
        [0x00, 0x00, 0x80, 0x00],
        [0x00, 0x00, 0x00, 0x00],
    ],
    segments: 12,
    radius_count: 3,
};

const EPS: f32 = 1e-5;

#[test]
fn the_ring_template_joins_each_pair_of_radii_with_one_strip() {
    let t = ring::ring_template(&GE34);
    // Two strips of 12 spokes, two vertices per spoke, two triangles per quad.
    assert_eq!(t.positions.len(), 2 * 12 * 2);
    assert_eq!(t.indices.len(), 2 * 12 * 6);
    assert_eq!(t.colors.len(), t.positions.len());
    // Spoke 0 points along +y; spoke 3 of 12 is a quarter turn toward +x.
    assert!((t.positions[0] - Vec3::new(0.0, 0.5, 0.0)).length() < EPS);
    assert!((t.positions[1] - Vec3::new(0.0, 1.0, 0.0)).length() < EPS);
    assert!((t.positions[2 * 3] - Vec3::new(0.5, 0.0, 0.0)).length() < EPS);
    let outer = 2 * 12 + 1;
    assert!((t.positions[outer] - Vec3::new(0.0, 2.0, 0.0)).length() < EPS);
    // Inner and outer edges carry their radius's colour as byte/255.
    let byte = |b: u8| b as f32 / 255.0;
    assert_eq!(t.colors[0], Vec4::new(0.0, 0.0, byte(0x80), 0.0));
    assert_eq!(
        t.colors[1],
        Vec4::new(byte(0x80), byte(0x4a), byte(0x7b), byte(0x80))
    );
    // The last quad of a strip closes on its first spoke.
    let last = &t.indices[11 * 6..12 * 6];
    assert_eq!(last, [22, 23, 0, 0, 23, 1]);
    for z in t.positions.iter().map(|p| p.z) {
        assert_eq!(z, 0.0);
    }
}

#[test]
fn a_ring_with_no_segments_or_one_radius_has_no_triangles() {
    let mut flat = GE34;
    flat.segments = 0;
    assert!(ring::ring_template(&flat).indices.is_empty());
    flat = GE34;
    flat.segments = -4;
    assert!(ring::ring_template(&flat).indices.is_empty());
    flat = GE34;
    flat.radius_count = 1;
    assert!(ring::ring_template(&flat).indices.is_empty());
}

#[test]
fn the_reference_diffuse_is_the_byte_product_shifted_by_seven_and_wraps() {
    let byte = |b: u8| b as f32 / 255.0;
    let ring = Vec4::new(byte(0x80), byte(0x4a), byte(0x7b), byte(0x80));
    // A neutral 0x80 element colour leaves the ring colour unchanged.
    let neutral = Vec4::splat(byte(0x80));
    assert_eq!(
        ring::reference_diffuse(ring, neutral),
        [byte(0x80), byte(0x4a), byte(0x7b), byte(0x80)]
    );
    // Half alpha halves the alpha byte, truncating.
    let half = Vec4::new(byte(0x80), byte(0x80), byte(0x80), byte(0x40));
    assert_eq!(ring::reference_diffuse(ring, half)[3], byte(0x40));
    // 0xFF * 0xFF >> 7 is 0x1FC, kept to 8 bits as 0xFC.
    assert_eq!(
        ring::reference_diffuse(Vec4::ONE, Vec4::ONE),
        [byte(0xFC); 4]
    );
}

fn ring_def() -> ParticleGeneratorDef {
    let mut d = def(f32::INFINITY, ROUTINE_FPS, 0);
    d.mesh_kind = ffxi_dat::particle_gen::ParticleMeshKind::RingMesh;
    d.distortion_model = true;
    d.ring = Some(GE34);
    d.init_color = [128.0 / 255.0; 4];
    d
}

// The element stays hidden as a surface, and its triangles reach the ring pass in world space.
#[test]
fn a_distortion_model_ring_sends_its_triangles_to_the_ring_pass() {
    const ONE_FRAME: f32 = 1.0;
    const OFFSET: Vec3 = Vec3::new(10.0, 2.0, -3.0);
    let mut world = child_test_world(ParticleSimulator::default());
    world.init_resource::<DistortionRingDraws>();
    let mut g = live(ring_def(), f32::INFINITY);
    g.template = ring::ring_template(&GE34);
    prime(&mut g);
    advance_generator(&mut g, ONE_FRAME);
    g.stopped = true;
    g.entity = world
        .spawn((
            Mesh3d(Handle::default()),
            GlobalTransform::from_translation(OFFSET),
            Visibility::Inherited,
        ))
        .id();
    let entity = g.entity;
    world.resource_mut::<ParticleSimulator>().generators.push(g);
    let mut schedule = Schedule::default();
    schedule.add_systems((tick_particle_simulator, sync_particle_meshes).chain());
    schedule.run(&mut world);

    assert_eq!(
        *world.get::<Visibility>(entity).unwrap(),
        Visibility::Hidden
    );
    let draws = world.resource::<DistortionRingDraws>();
    // Both strips keep one edge with alpha 0x80, so every triangle is drawn.
    assert_eq!(draws.vertices.len(), 2 * 12 * 6);
    // One element, so the pass takes one scene copy for it.
    assert_eq!(draws.elements.len(), 1);
    assert_eq!(draws.elements[0].range, 0..2 * 12 * 6);
    let peak = draws
        .vertices
        .iter()
        .map(|v| v.diffuse[3])
        .fold(0.0, f32::max);
    assert!(peak > 0.0, "the middle radius carries alpha");
    let centre = draws.vertices.iter().map(|v| v.world).sum::<Vec3>() / draws.vertices.len() as f32;
    assert!(
        centre.distance(OFFSET) < 0.5,
        "the ring sits on its entity: {centre:?}"
    );

    // The next frame clears the list before it refills it.
    world.resource_mut::<ParticleSimulator>().generators.clear();
    schedule.run(&mut world);
    let draws = world.resource::<DistortionRingDraws>();
    assert!(draws.vertices.is_empty() && draws.elements.is_empty());
}

// A distortion-model mesh reaches the pass as a mesh element. It samples the copy where the mesh
// stands and draws moved by the op 0x32 offset along both of the element's local x and y. Its
// sort offset places it among the transparent draws.
#[test]
fn a_distortion_model_mesh_draws_shifted_and_samples_where_it_stands() {
    const ONE_FRAME: f32 = 1.0;
    const OFFSET: f32 = 0.25;
    let mut definition = ring_def();
    definition.mesh_kind = ParticleMeshKind::StaticMesh;
    definition.haze_offset = Some(OFFSET);
    // Barblizzard's dis0 offset (DAT 2861).
    definition.sort_offset = -0.6;
    let mut world = child_test_world(ParticleSimulator::default());
    world.init_resource::<DistortionRingDraws>();
    let mut g = live(definition, f32::INFINITY);
    g.template = ring::ring_template(&GE34);
    g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
    prime(&mut g);
    advance_generator(&mut g, ONE_FRAME);
    g.stopped = true;
    g.entity = world
        .spawn((
            Mesh3d(Handle::default()),
            GlobalTransform::IDENTITY,
            Visibility::Inherited,
        ))
        .id();
    let entity = g.entity;
    world.resource_mut::<ParticleSimulator>().generators.push(g);
    let mut schedule = Schedule::default();
    schedule.add_systems((tick_particle_simulator, sync_particle_meshes).chain());
    schedule.run(&mut world);

    assert_eq!(
        *world.get::<Visibility>(entity).unwrap(),
        Visibility::Hidden
    );
    let draws = world.resource::<DistortionRingDraws>();
    assert_eq!(draws.elements.len(), 1);
    assert_eq!(draws.elements[0].kind, RingElementKind::Mesh);
    assert_eq!(draws.elements[0].sort_bias, 0.6);
    assert_eq!(draws.elements[0].near_shift, 0.6);
    let shift = draws.vertices[0].world - draws.vertices[0].sample;
    // A screen billboard's local y points down the screen.
    assert!(shift.x > 0.0, "{shift}");
    assert!((shift.y + shift.x).abs() < EPS, "{shift}");
    assert!(shift.z.abs() < EPS, "{shift}");
    for v in &draws.vertices {
        assert!((v.world - v.sample - shift).length() < EPS);
    }
}

// A weather generator's distortion mesh stays undrawn, as the reference draws nothing for the
// Heat Wave mesh.
#[test]
fn a_weather_distortion_mesh_draws_nothing() {
    let mut definition = ring_def();
    definition.mesh_kind = ParticleMeshKind::StaticMesh;
    let mut g = live(definition, f32::INFINITY);
    assert!(distortion_mesh::draws(&g));
    g.weather_container = true;
    assert!(!distortion_mesh::draws(&g));
}

// A ring under a hidden owner sends nothing to the ring pass.
#[test]
fn a_distortion_ring_under_a_hidden_owner_draws_nothing() {
    const ONE_FRAME: f32 = 1.0;
    let mut world = child_test_world(ParticleSimulator::default());
    world.init_resource::<DistortionRingDraws>();
    let owner = world
        .spawn((Visibility::Hidden, InheritedVisibility::HIDDEN))
        .id();
    let mut g = live(ring_def(), f32::INFINITY);
    g.template = ring::ring_template(&GE34);
    prime(&mut g);
    advance_generator(&mut g, ONE_FRAME);
    g.stopped = true;
    g.entity = world
        .spawn((
            Mesh3d(Handle::default()),
            GlobalTransform::IDENTITY,
            Visibility::Inherited,
            ChildOf(owner),
        ))
        .id();
    world.resource_mut::<ParticleSimulator>().generators.push(g);
    let mut schedule = Schedule::default();
    schedule.add_systems((tick_particle_simulator, sync_particle_meshes).chain());
    schedule.run(&mut world);
    assert!(world.resource::<DistortionRingDraws>().vertices.is_empty());

    world.entity_mut(owner).insert(InheritedVisibility::VISIBLE);
    schedule.run(&mut world);
    assert!(!world.resource::<DistortionRingDraws>().vertices.is_empty());
}

// eis3/ge34 in DAT file 0 carries the ring setup the reference draw log shows. Skips without a
// retail install.
#[test]
fn the_blizzaga_ring_ge34_reads_its_ring_setup_from_the_dat() {
    const FILE_0: u32 = 0;
    let Some(bytes) = zone_bytes(FILE_0) else {
        eprintln!("skipping: no retail DAT root (set FFXI_DAT_PATH)");
        return;
    };
    let mut directory = [0u8; 4];
    let mut found = None;
    for chunk in ffxi_dat::chunk::walk(&bytes).flatten() {
        match ffxi_dat::ChunkKind::from_u8(chunk.kind) {
            Some(ffxi_dat::ChunkKind::Rmp) => directory = chunk.name,
            Some(ffxi_dat::ChunkKind::Generator)
                if &directory == b"eis3" && &chunk.name == b"ge34" =>
            {
                found = ParticleGeneratorDef::parse_detailed(chunk.data, &mut |_, _, _, _, _| {})
                    .ok()
                    .flatten();
            }
            _ => {}
        }
    }
    let ge34 = found.expect("DAT file 0 declares eis3/ge34");
    assert!(ge34.distortion_model);
    assert_eq!(
        ge34.mesh_kind,
        ffxi_dat::particle_gen::ParticleMeshKind::RingMesh
    );
    let ring = ge34.ring.expect("ge34 carries op 0x3A");
    // The shipped radii are a few ulps off the round values.
    for (dat, expected) in ring.radii.iter().zip(GE34.radii) {
        assert!((dat - expected).abs() < EPS, "{:?}", ring.radii);
    }
    assert_eq!(ring.colors, GE34.colors);
    assert_eq!(ring.segments, GE34.segments);
    assert_eq!(ring.radius_count, GE34.radius_count);
}

// The Cure ring elements care/prn0 and prn1 are plain rings (no distortion bit). Their per-radius
// colours are the violet of the reference haze: the middle radius is the brightest band. Skips
// without a retail install.
#[test]
fn the_cure_rings_prn0_and_prn1_read_violet_ring_colours_from_the_dat() {
    const CURE_EFFECT_FILE: u32 = 0xAF0 + 1;
    let Some(bytes) = zone_bytes(CURE_EFFECT_FILE) else {
        eprintln!("skipping: no retail DAT root (set FFXI_DAT_PATH)");
        return;
    };
    let mut directory = [0u8; 4];
    let mut found = Vec::new();
    for chunk in ffxi_dat::chunk::walk(&bytes).flatten() {
        match ffxi_dat::ChunkKind::from_u8(chunk.kind) {
            Some(ffxi_dat::ChunkKind::Rmp) => directory = chunk.name,
            Some(ffxi_dat::ChunkKind::Generator)
                if &directory == b"care" && matches!(&chunk.name, b"prn0" | b"prn1") =>
            {
                found.extend(
                    ParticleGeneratorDef::parse_detailed(chunk.data, &mut |_, _, _, _, _| {})
                        .ok()
                        .flatten(),
                );
            }
            _ => {}
        }
    }
    assert_eq!(found.len(), 2, "care declares prn0 and prn1");
    for def in found {
        assert_eq!(
            def.mesh_kind,
            ffxi_dat::particle_gen::ParticleMeshKind::RingMesh
        );
        assert!(!def.distortion_model);
        let ring = def.ring.expect("the care rings carry op 0x3A");
        assert_eq!(ring.segments, 8);
        assert_eq!(ring.radius_count, 3);
        assert!((ring.radii[1] - 3.8).abs() < 1e-3 && (ring.radii[2] - 6.4).abs() < 1e-3);
        // Violet: blue above red above green at the bright middle radius.
        let [r, g, b, a] = ring.colors[1];
        assert!(b > r && r > g && a > 0, "{:?}", ring.colors[1]);
        let t = ring::ring_template(&ring);
        assert_eq!(t.indices.len(), 2 * 8 * 6, "two bands of eight quads");
        assert!(t.colors.iter().any(|c| c.z > c.x && c.x > c.y));
    }
}

// A plain ring element resolves to its ring triangles; only a ring with no setup stays empty.
#[test]
fn a_plain_ring_element_resolves_to_ring_geometry() {
    let mut d = def(f32::INFINITY, ROUTINE_FPS, 0);
    d.mesh_kind = ffxi_dat::particle_gen::ParticleMeshKind::RingMesh;
    d.distortion_model = false;
    let mut images = Assets::<Image>::default();
    let assets = ActionAssets::default();
    d.ring = Some(GE34);
    let (template, _, tex, _) =
        resolve_mesh(&assets, None, [0; 4], &d, &mut images, false).expect("ring resolves");
    assert!(tex.is_none());
    assert_eq!(template.indices.len(), 2 * 12 * 6);
    d.ring = None;
    let (template, _, _, _) =
        resolve_mesh(&assets, None, [0; 4], &d, &mut images, false).expect("ring resolves");
    assert!(template.indices.is_empty());
}
