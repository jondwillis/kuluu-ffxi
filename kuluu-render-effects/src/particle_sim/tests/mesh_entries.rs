//! The draws of effect meshes with several entries (docs/charts/effects-mesh-entry-textures.md).

use super::*;
use ffxi_dat::particle_gen::ParticleBlend;

/// Avenger's Roll.
const ROLL_FILE_ID: u32 = 4678;

/// The first inner card of the roll shows its back, its face and the numeral I.
#[test]
fn real_dat_roll_card_draws_three_textures() {
    let Some(assets) = retail_assets(ROLL_FILE_ID) else {
        return;
    };
    let (dir, def) = assets
        .particle_def_scoped(NO_LOCAL_DIR, b"c100")
        .expect("the roll ships the card generator");
    assert_eq!(def.mesh_id, *b"c1  ");
    let mut images = Assets::<Image>::default();
    let (template, _, texture, path) =
        resolve_routine_mesh(&assets, None, dir, def, &mut images).expect("the card mesh");
    let parts = &template.parts;
    let counts: Vec<usize> = parts.iter().map(|part| part.index_count).collect();
    assert_eq!(counts, [48, 48, 24]);
    assert_eq!(counts.iter().sum::<usize>(), template.indices.len());
    assert!(parts.iter().all(|part| part.path == D3mDrawPath::D3m));
    assert_eq!(
        (texture, path),
        (parts[0].texture.clone(), D3mDrawPath::D3m)
    );

    let pixels: Vec<_> = parts
        .iter()
        .map(|part| {
            let handle = part.texture.as_ref().expect("each name resolves");
            images.get(handle).expect("the image").data.clone()
        })
        .collect();
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        assert!(pixels[a] != pixels[b], "parts {a} and {b}");
    }
}

/// Two elements of a mesh with two parts: in each part the farther element draws first.
#[test]
fn each_part_holds_the_farther_element_first() {
    let mut g = live(def(1000.0, 1.0, 1), f32::MAX);
    g.def.blend = ParticleBlend::Blend;
    g.template.positions = vec![Vec3::ZERO; 6];
    g.template.uvs = vec![[0.0, 0.0]; 6];
    g.template.indices = (0..6).collect();
    g.template.colors = vec![Vec4::ONE; 6];
    g.template.parts = [D3mDrawPath::D3m, D3mDrawPath::D3mUntextured]
        .map(|path| mesh_parts::TemplatePart {
            index_count: 3,
            texture: None,
            path,
        })
        .to_vec();
    for depth in [5.0, 9.0] {
        emit(&mut g, 1000.0);
        g.particles.last_mut().unwrap().pos = Vec3::NEG_Z * depth;
    }
    let view = CameraView {
        rot: Quat::IDENTITY,
        pos: Vec3::ZERO,
    };
    g.view_depth_axis = Some((Vec3::ZERO, Vec3::NEG_Z));
    let clock = CelestialClock::default();
    let mut first = empty_mesh();
    rebuild_mesh(&g, view, &clock, &mut first);
    element_draws::order_parts(&g, view, &clock, &mut first);
    let later = mesh_parts::split(&mut first, &g.template.parts).expect("two parts");
    assert_eq!(later.len(), 1);
    for part in [&first, &later[0]] {
        let Some(Indices::U32(indices)) = part.indices() else {
            panic!("u32 indices");
        };
        let points = part
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|values| values.as_float3())
            .unwrap();
        let depths: Vec<f32> = indices.iter().map(|&i| -points[i as usize][2]).collect();
        assert_eq!(depths, [9.0, 9.0, 9.0, 5.0, 5.0, 5.0]);
    }
}
