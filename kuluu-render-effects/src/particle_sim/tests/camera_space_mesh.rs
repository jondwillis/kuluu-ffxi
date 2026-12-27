//! A non-distortion generator with the element projection draws its mesh in camera space
//! (docs/camera-space-distortion-observations-20261220.json; gef2 `g101` of ROM3/7/41).

use super::*;
use bevy::mesh::VertexAttributeValues::{Float32x3, Float32x4};

/// `g101` and its mesh template, read from ROM3/7/41 (file id 51244).
fn g101() -> Option<LiveGenerator> {
    let bytes = kuluu_render_core::test_support::zone_dat(51244)?;
    let (_, mut assets, _) = crate::scheduler_runtime::parse_action_bytes(&bytes);
    // The event loads the file on demand, outside a zone load, so its meshes keep raw colours.
    assets.apply_d3m_load_context(kuluu_render_gfx::action_assets::EffectFileLoad::OutsideZoneLoad);
    let def = *assets.particle_def(*b"gef2", b"g101")?;
    let mut images = Assets::<Image>::default();
    let (template, frames, _, path) =
        resolve_routine_mesh(&assets, None, *b"gef2", &def, &mut images).expect("mesh g1");
    let mut g = LiveGenerator::new(
        def,
        GeneratorTracks::resolve(&def, *b"gef2", &assets, None),
        template,
        frames,
        path,
        Handle::default(),
        Entity::from_raw_u32(9).unwrap(),
        Vec3::ZERO,
    );
    g.setup_position = Vec3::from_array(def.base_position);
    haze::place_in_camera_space(&mut g);
    Some(g)
}

fn build(g: &LiveGenerator, xy_scale: f32) -> Mesh {
    let mut g = g.clone();
    g.element_xy_scale = xy_scale;
    let mut mesh = empty_mesh();
    let view = CameraView {
        rot: Quat::IDENTITY,
        pos: Vec3::ZERO,
    };
    rebuild_mesh(&g, view, &CelestialClock::default(), &mut mesh);
    mesh
}

fn positions(mesh: &Mesh) -> Vec<Vec3> {
    let Some(Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        panic!("positions");
    };
    p.iter().map(|v| Vec3::from_array(*v)).collect()
}

/// The reference census: one live element at (0, 0, 0.11) with colour 0x32808080, blended
/// additively, in the camera-space class.
#[test]
fn real_dat_g101_is_one_camera_space_additive_element() {
    let Some(mut g) = g101() else {
        return;
    };
    assert!(g.def.element_projection);
    assert_eq!(g.def.blend, ffxi_dat::particle_gen::ParticleBlend::Additive);
    assert!(g.camera_space);
    for _ in 0..6 {
        advance_generator(&mut g, 1.0);
    }
    assert_eq!(g.particles.len(), 1, "one live element");
    let at = particle_world(&g, &g.particles[0]);
    assert!(at.truncate().length() < 1e-4, "{at:?}");
    assert!((at.z + 0.11).abs() < 1e-4, "{at:?}");
    let draw = particle_draw(&g, &g.particles[0], &CelestialClock::default());
    let argb = [draw.factor_alpha, draw.factor_rgb.x, draw.factor_rgb.y];
    let alpha = expected_factor_alpha(0x32 as f32 / 255.0);
    assert!((argb[0] - alpha).abs() < 1e-3, "{argb:?}");
    assert!((argb[1] - 0x80 as f32 / 255.0).abs() < 1e-3, "{argb:?}");
}

/// The quad covers the viewport under the element projection (P0 1.0814, P5 1.8229) and keeps
/// covering it once the scene camera's own projection draws it.
#[test]
fn real_dat_g101_quad_covers_the_viewport_in_the_scene_projection() {
    let Some(mut g) = g101() else {
        return;
    };
    for _ in 0..6 {
        advance_generator(&mut g, 1.0);
    }
    let (p0, p5) = (1.0814_f32, 1.8229_f32);
    let scene_cot = 2.0142_f32;
    let scale = haze::mesh_view_scale(Some(scene_cot));
    let aspect = p5 / p0;
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for v in positions(&build(&g, scale)) {
        assert!((v.z + 0.20).abs() < 1e-4, "draw depth {v:?}");
        let ndc = Vec2::new(v.x * scene_cot / aspect, v.y * scene_cot) / -v.z;
        lo = lo.min(ndc);
        hi = hi.max(ndc);
    }
    assert!(
        lo.x <= -1.0 && lo.y <= -1.0 && hi.x >= 1.0 && hi.y >= 1.0,
        "{lo} {hi}"
    );
}

/// Mid-grey 0.30 plus g101: MODULATE2X(0x80 vertex, 0x80 factor) times MODULATE4X(0x80, 0x32)
/// adds 0.199 per channel (draw log run5 alive_0 #207).
#[test]
fn g101_adds_the_reference_wash_to_a_mid_grey_target() {
    let Some(mut g) = g101() else {
        return;
    };
    for _ in 0..6 {
        advance_generator(&mut g, 1.0);
    }
    let mesh = build(&g, 1.0);
    let (Some(Float32x4(colours)), Some(Float32x4(factors))) = (
        mesh.attribute(Mesh::ATTRIBUTE_COLOR),
        mesh.attribute(Mesh::ATTRIBUTE_TANGENT),
    ) else {
        panic!("colour and factor attributes");
    };
    let (d, f) = (Vec4::from_array(colours[0]), Vec4::from_array(factors[0]));
    let rgb = (2.0 * d.x * f.x).min(1.0);
    let alpha = (4.0 * d.w * f.w).min(1.0);
    let added = rgb * alpha;
    let wash = expected_factor_alpha(0.199);
    assert!((added - wash).abs() < 0.01, "added {added}");
}

/// The mesh takes the camera's transform of this frame, not the propagated one of the last.
#[test]
fn a_view_space_mesh_rides_the_current_camera_transform() {
    use bevy::ecs::system::RunSystemOnce;

    let stale = Transform::from_xyz(1.0, 0.0, 0.0);
    let current = Transform::from_xyz(2.0, 3.0, 4.0).with_rotation(Quat::from_rotation_y(0.5));
    let mut world = World::new();
    world.spawn((OperatorCamera, current, GlobalTransform::from(stale)));
    let mut sim = ParticleSimulator::default();
    let mut meshes = Vec::new();
    for view_space in [true, false] {
        let mesh = world
            .spawn((Mesh3d(Handle::default()), Transform::IDENTITY))
            .id();
        let mut g = live(def(600.0, 1.0, 1), 0.0);
        g.entity = mesh;
        if view_space {
            haze::place_in_camera_space(&mut g);
        }
        sim.generators.push(g);
        meshes.push(mesh);
    }
    world.insert_resource(sim);
    world
        .run_system_once(ride_camera_with_view_space_meshes)
        .unwrap();
    assert_eq!(world.get::<Transform>(meshes[0]), Some(&current));
    assert_eq!(
        world.get::<Transform>(meshes[1]),
        Some(&Transform::IDENTITY)
    );
}

/// The Chocobo Circuit banners (`no10`, `str0`, `ttl0`) are camera-space quads whose texture top
/// is at DAT -y, and their base position is at or above the centre in DAT -y.
#[test]
fn a_camera_space_quad_draws_dat_minus_y_above() {
    let mut d = def(600.0, 1.0, 1);
    d.element_projection = true;
    d.camera_billboard = false;
    d.billboard = ParticleBillboard::None;
    d.base_position = [0.0, -0.01, 0.125];
    let mut g = live(d, 0.0);
    g.setup_position = Vec3::from_array(d.base_position);
    g.template.positions = vec![Vec3::NEG_Y, Vec3::Y, Vec3::X];
    haze::place_in_camera_space(&mut g);
    advance_generator(&mut g, 1.0);

    let drawn = positions(&build(&g, 1.0));
    let (top, bottom) = (drawn[0], drawn[1]);
    assert!(top.y > bottom.y, "texture top below: {top:?} {bottom:?}");
    assert!(
        top.y + bottom.y > 0.0,
        "base below centre: {top:?} {bottom:?}"
    );
}
