use super::*;
use ffxi_dat::weighted_mesh::{Pose, WeightedMesh};
use kuluu_render_core::test_support::zone_dat;
use kuluu_render_gfx::action_assets::parse_action_tree;

/// A one-triangle mesh whose vertices all sit at height `y`.
fn triangle(y: f32) -> std::sync::Arc<WeightedMesh> {
    std::sync::Arc::new(WeightedMesh {
        texture: Default::default(),
        poses: vec![Pose {
            positions: vec![[0.0, y, 0.0]; 3],
            normals: vec![[0.0, 1.0, 0.0]],
        }],
        corners: vec![(0, 0), (1, 0), (2, 0)],
        uvs: vec![[0.0; 2]; 3],
        colors: vec![[128; 4]; 3],
    })
}

/// A weighted link takes the mesh in the generator's own directory, then the mesh of that name
/// elsewhere in the DAT, and only then the global effect directory.
#[test]
fn a_weighted_link_widens_from_its_directory_to_the_dat_and_then_to_the_global_tier() {
    const OWN: f32 = 1.0;
    const DAT: f32 = 2.0;
    const GLOBAL: f32 = 3.0;
    const LINK: [u8; 4] = *b"wave";
    let mut definition = def(60.0, 1.0, 1);
    definition.mesh_kind = ParticleMeshKind::WeightedMesh;
    definition.mesh_id = LINK;
    let mut assets = ActionAssets::default();
    let mut global = ActionAssets::default();
    global
        .weighted_meshes_by_name
        .insert(LINK, triangle(GLOBAL));
    let height = |assets: &ActionAssets, dir: [u8; 4]| {
        let mut images = Assets::<Image>::default();
        resolve_routine_mesh(assets, Some(&global), dir, &definition, &mut images)
            .expect("a tier holds the mesh")
            .0
            .positions[0]
            .y
    };
    assert_eq!(height(&assets, *b"kuj1"), GLOBAL);
    assets.weighted_meshes_by_name.insert(LINK, triangle(DAT));
    assert_eq!(height(&assets, *b"kuj1"), DAT);
    assets
        .weighted_meshes
        .insert((*b"kuj1", LINK), triangle(OWN));
    assert_eq!(height(&assets, *b"kuj1"), OWN);
    assert_eq!(height(&assets, *b"kuj2"), DAT);
}

/// Routines start these generators, and their weighted mesh lies in the enclosing `effe`
/// directory: `mant` of the Manaclipper, the birds `tori` of the Silver Sea route and the
/// Stellar Fulcrum event routines `evnt` and `hjm1`
/// (docs/weighted-mesh-link-scope-implement-084c-w803-20261227.json). Three of the linked names
/// also name a D3m, which must not replace the weighted mesh.
#[test]
fn real_dat_routine_generators_bind_the_weighted_mesh_of_the_enclosing_directory() {
    for (file, expected) in [(103, 1), (158, 6), (279, 14)] {
        let Some(bytes) = zone_dat(file) else {
            return;
        };
        let (_, assets, _) = parse_action_tree(&ffxi_dat::chunk::walk_tree(&bytes));
        let mut widened = 0;
        for (&(dir, name), def) in &assets.particle_defs_by_dir {
            if def.mesh_kind != ParticleMeshKind::WeightedMesh
                || def.auto_run
                || assets.weighted_meshes.contains_key(&(dir, def.mesh_id))
            {
                continue;
            }
            let label = format!(
                "file {file} {}/{}",
                String::from_utf8_lossy(&dir),
                String::from_utf8_lossy(&name)
            );
            let mesh = assets
                .weighted_mesh(dir, &def.mesh_id)
                .unwrap_or_else(|| panic!("{label} finds its mesh"));
            let mut images = Assets::<Image>::default();
            let (template, poses, texture, path) =
                resolve_routine_mesh(&assets, None, dir, def, &mut images)
                    .unwrap_or_else(|| panic!("{label} draws"));
            assert_eq!(template.positions.len(), mesh.corners.len(), "{label}");
            assert_eq!(poses.len(), mesh.poses.len(), "{label}");
            assert!(texture.is_some(), "{label} binds the mesh's texture");
            assert_eq!(path, SHEET_DRAW_PATH, "{label}");
            widened += 1;
        }
        assert_eq!(widened, expected, "file {file}");
    }
}
