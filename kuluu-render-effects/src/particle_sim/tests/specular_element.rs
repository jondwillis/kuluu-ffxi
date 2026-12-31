//! The specular-element class (docs/particle-specular-element-observations-20261214.json).

use super::*;
use bevy::mesh::VertexAttributeValues::{Float32x3, Float32x4};

use crate::ffxi_particle_material::{FfxiParticleMaterial, ParticleFog};

fn specular_def() -> ParticleGeneratorDef {
    ParticleGeneratorDef {
        specular_element: true,
        specular: Some(ffxi_dat::particle_gen::SpecularParams {
            vector: [0.0; 3],
            texture: Some(*b"kori"),
            unknown_a: 10.0,
            unknown_b: 30.0,
            color_rgba: [128, 128, 128, 255],
            flags: 3,
        }),
        ..Default::default()
    }
}

fn lit_triangle(def: ParticleGeneratorDef) -> LiveGenerator {
    let mut g = celestial(def);
    g.vel_basis = Vec3::ONE;
    g.template = SpriteTemplate {
        positions: vec![Vec3::ZERO; 3],
        uvs: vec![[0.0, 0.0]; 3],
        indices: vec![0, 1, 2],
        colors: vec![Vec4::new(0.5, 0.5, 0.5, 0.25); 3],
        normals: vec![Vec3::Y, Vec3::NEG_Y, Vec3::X],
        parts: Vec::new(),
    };
    g
}

fn rebuilt(g: &LiveGenerator) -> Mesh {
    let clock = CelestialClock {
        element_light: ElementLight {
            ambient: Vec3::splat(0.25),
            lights: [(Vec3::Y, Vec3::splat(0.5)), (Vec3::NEG_Y, Vec3::ZERO)],
        },
        ..Default::default()
    };
    let mut mesh = empty_mesh();
    rebuild_mesh(g, view(Quat::IDENTITY), &clock, &mut mesh);
    mesh
}

// The class draws its vertex colour unlit and carries the normals the layer reads. The DAT
// decoder clears `lit` and `fog_enabled` for it.
#[test]
fn a_specular_element_draws_unlit_with_normals() {
    let mesh = rebuilt(&lit_triangle(specular_def()));
    let Some(Float32x4(colours)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else {
        panic!("rebuilt mesh has f32x4 colours");
    };
    assert!(colours
        .iter()
        .all(|c| Vec4::from_array(*c).abs_diff_eq(Vec4::new(0.5, 0.5, 0.5, 0.25), 1e-6)));
    let Some(Float32x3(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL) else {
        panic!("a specular element's mesh carries normals");
    };
    assert_eq!(normals.len(), colours.len());
    assert_eq!(normals[0], [0.0, 1.0, 0.0]);
}

// The specular class is the one lit class the reference normalises. Its normals stay unit
// length at a small element scale, and its colour stays unlit.
#[test]
fn a_specular_element_keeps_unit_normals_at_a_small_scale() {
    let mut g = lit_triangle(specular_def());
    g.particles[0].scale = Vec2::new(0.02, 0.02);
    g.particles[0].scale_z = 0.03;
    let mesh = rebuilt(&g);
    let Some(Float32x4(colours)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else {
        panic!("rebuilt mesh has f32x4 colours");
    };
    assert!(colours
        .iter()
        .all(|c| Vec4::from_array(*c).abs_diff_eq(Vec4::new(0.5, 0.5, 0.5, 0.25), 1e-6)));
    let Some(Float32x3(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL) else {
        panic!("a specular element's mesh carries normals");
    };
    assert_eq!(normals[0], [0.0, 1.0, 0.0]);
    assert_eq!(normals[1], [0.0, -1.0, 0.0]);
    assert_eq!(normals[2], [1.0, 0.0, 0.0]);
}

// Each element of one generator draws its highlight at its own life progress.
#[test]
fn a_tracked_highlight_turns_with_the_age_of_each_element() {
    use crate::ffxi_particle_material::{ATTRIBUTE_SPECULAR_TINT, ATTRIBUTE_SPECULAR_TURN};
    let mut g = lit_triangle(specular_def());
    let plain = rebuilt(&g);
    assert!(plain.attribute(ATTRIBUTE_SPECULAR_TURN).is_none());

    g.tracks.specular.rotation[1] = Some(KeyFrameTrack {
        points: vec![(0.0, 0.0), (1.0, 1.0)],
        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
    });
    g.particles[0].life_frames = 100.0;
    g.particles[0].age_frames = 0.0;
    emit(&mut g, 100.0);
    g.particles[1].age_frames = 50.0;
    let mesh = rebuilt(&g);
    let Some(Float32x4(turns)) = mesh.attribute(ATTRIBUTE_SPECULAR_TURN) else {
        panic!("a tracked element carries its rotation");
    };
    let Some(Float32x3(tints)) = mesh.attribute(ATTRIBUTE_SPECULAR_TINT) else {
        panic!("a tracked element carries its colour");
    };
    assert_eq!((turns.len(), tints.len()), (6, 6));
    let mut angles: Vec<f32> = [turns[0], turns[3]]
        .map(|turn| Quat::from_array(turn).angle_between(Quat::IDENTITY))
        .to_vec();
    angles.sort_by(f32::total_cmp);
    // The class adds a quarter turn, and half of the life adds another.
    assert!((angles[0] - std::f32::consts::FRAC_PI_2).abs() < 5e-3);
    assert!((angles[1] - std::f32::consts::PI).abs() < 5e-3);
    assert!(tints
        .iter()
        .all(|tint| (tint[0] - 128.0 / 255.0).abs() < 1e-6));
}

// Every other element keeps its mesh layout and its lighting.
#[test]
fn a_plain_lit_element_carries_no_normals() {
    let mut def = specular_def();
    def.specular_element = false;
    def.lit = true;
    let mesh = rebuilt(&lit_triangle(def));
    assert!(mesh.attribute(Mesh::ATTRIBUTE_NORMAL).is_none());
    let Some(Float32x4(colours)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else {
        panic!("rebuilt mesh has f32x4 colours");
    };
    assert!(Vec4::from_array(colours[0]).abs_diff_eq(Vec4::new(0.375, 0.375, 0.375, 0.25), 1e-6));
}

// The class turns fog off and keeps the raw TEXTUREFACTOR alpha at blend byte 0x44.
#[test]
fn a_specular_element_is_unfogged_and_keeps_its_factor_alpha() {
    let mut def = specular_def();
    def.blend_byte = D3M_BLEND_BYTE_44;
    assert_eq!(ParticleFog::for_def(&def), ParticleFog::Off);
    assert_eq!(tfactor_alpha(&def, D3mDrawPath::D3m, 0.502), 0.502);
    def.specular_element = false;
    def.fog_enabled = true;
    assert_eq!(ParticleFog::for_def(&def), ParticleFog::Black);
    assert_eq!(tfactor_alpha(&def, D3mDrawPath::D3m, 0.502), 1.0);
}

// Model 9, the Ice Elemental: ele0 is a specular element whose 0x55 names `kori` with colour
// 0x80 grey and flags 3. Skips without a retail install.
#[test]
fn real_dat_ice_elemental_body_takes_the_kori_specular_layer() {
    let Some(assets) = retail_assets(kuluu_render_actors::look_resolver::npc_dat_id(9)) else {
        return;
    };
    let root = ffxi_dat::archive::open_test_install().expect("install opened above");
    let path = root
        .resolve(kuluu_render_actors::look_resolver::npc_dat_id(9))
        .expect("model 9 resolves")
        .path_under(&root);
    let bytes = std::fs::read(path).expect("installed model 9");
    let defs: Vec<_> = ffxi_dat::walk(&bytes)
        .filter_map(Result::ok)
        .filter(|c| ffxi_dat::ChunkKind::from_u8(c.kind) == Some(ffxi_dat::ChunkKind::Generator))
        .filter_map(|c| Some((c.name, ParticleGeneratorDef::parse(c.data).ok().flatten()?)))
        .collect();
    let ele0 = defs
        .iter()
        .find(|(name, _)| name == b"ele0")
        .map(|(_, def)| *def)
        .expect("model 9 declares ele0");
    assert!(ele0.specular_element && !ele0.lit && !ele0.fog_enabled);
    let params = ele0.specular.expect("ele0 carries a 0x55 record");
    assert_eq!(params.texture, Some(*b"kori"));
    assert_eq!(params.flags, 3);

    let mut images = Assets::<Image>::default();
    let (_, uniform) =
        specular::specular_layer(&ele0, D3mDrawPath::D3m, &assets, None, &mut images)
            .expect("kori resolves");
    assert_eq!(uniform.params, Vec4::new(1.0, 1.0, 0.0, 0.0));
    assert!((uniform.tint.x - 128.0 / 255.0).abs() < 1e-6);
    let material = FfxiParticleMaterial::for_def(&ele0, None, 0, D3mDrawPath::D3m)
        .with_specular(Some((Handle::default(), uniform)));
    assert!(material.has_specular_layer());

    // Every generator that sets the flag in this model resolves its texture.
    for (name, def) in defs.iter().filter(|(_, def)| def.specular_element) {
        assert!(
            specular::specular_layer(def, D3mDrawPath::D3m, &assets, None, &mut images).is_some(),
            "{} has no specular texture",
            String::from_utf8_lossy(name)
        );
    }
}
