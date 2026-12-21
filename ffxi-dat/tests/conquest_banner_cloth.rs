//! Pins the Conquest Banner flag (NPC model 817, DAT 2117) as a cloth mesh.
//! Its idle motion holds the flag's bone still, so only the cloth block can move the flag.
//! Self-skips without an install.

use ffxi_dat::archive::open_test_install;
use ffxi_dat::chunk::walk;
use ffxi_dat::datid::DatId;
use ffxi_dat::{skel, skel_anim, skel_mesh};

const BANNER_DAT: u32 = 2117;
const KIND_SKEL_MESH: u8 = 0x2A;
const KIND_SKEL_ANIM: u8 = 0x2B;
const KIND_SKELETON: u8 = 0x29;
const FLAG_BONE: u16 = 1;

fn banner_bytes() -> Option<Vec<u8>> {
    let root = open_test_install()?;
    let loc = root.resolve(BANNER_DAT).expect("DAT 2117 resolves");
    Some(std::fs::read(root.path_of(&loc)).expect("DAT 2117 reads"))
}

#[test]
fn banner_flag_is_a_cloth_mesh_on_a_still_bone() {
    let Some(bytes) = banner_bytes() else {
        return;
    };
    let chunks: Vec<_> = walk(&bytes).map(|c| c.expect("chunk walk")).collect();

    let flag = chunks
        .iter()
        .find(|c| c.kind == KIND_SKEL_MESH && &c.name == b"hf_f")
        .expect("hf_f mesh");
    let mesh = skel_mesh::parse(DatId::from_name(&flag.name), flag.data);
    let cloth = mesh.meshes[0].cloth.as_ref().expect("hf_f carries cloth");
    let spec = &cloth.spec;

    // The baseline motion queue admits a resource by this list; without it the banner never poses.
    assert_eq!(mesh.motion_membership, Some(vec![FLAG_BONE]));

    assert_eq!(spec.particles.len(), 44);
    assert!(spec
        .particles
        .iter()
        .all(|p| p.joint_index0 == FLAG_BONE && p.joint0_weight == 1.0));
    let locked: Vec<usize> = (0..spec.particles.len())
        .filter(|&i| spec.particles[i].locked)
        .collect();
    assert_eq!(locked, (0..7).collect::<Vec<_>>());
    assert!(locked.iter().all(|&i| spec.particles[i].p0[1] == -3.6));

    assert_eq!(spec.adjacent.len(), 79);
    assert_eq!(spec.diagonal.len(), 60);
    let first = spec.adjacent[0];
    assert_eq!(
        (first.a, first.b, first.a_fixed, first.b_fixed),
        (1, 0, true, true)
    );
    assert!((first.rest_length - 0.3384).abs() < 1e-4);
    assert_eq!(
        [
            spec.adjacent_spring,
            spec.diagonal_spring,
            spec.damping,
            spec.gravity,
            spec.movement,
        ],
        [0.69, 0.63, 0.92, 0.06, 0.11]
    );
    assert_eq!(spec.collision_spheres, [0, 1, 2, 3, 0]);

    // Four spheres down the pole, all on the flag bone, on the far side from the flag plane.
    let skeleton = chunks
        .iter()
        .find(|c| c.kind == KIND_SKELETON && &c.name == b"flag")
        .expect("flag skeleton");
    let spheres = skel::collision_spheres(skeleton.data);
    assert_eq!(spheres.len(), 4);
    for (sphere, y) in spheres.iter().zip([-3.27, -2.81, -2.39, -1.93]) {
        assert_eq!(sphere.joint, usize::from(FLAG_BONE));
        assert!((sphere.radius - 0.33).abs() < 1e-6);
        let [x, sy, z] = sphere.offset;
        assert!(x == 0.0 && (sy - y).abs() < 1e-5 && (z - 0.18).abs() < 1e-6);
    }
    assert!(mesh
        .meshes
        .iter()
        .filter_map(|m| m.cloth.as_ref())
        .all(|c| !c.particle_of_vertex.is_empty()
            && c.particle_of_vertex.iter().all(|&i| usize::from(i) < 44)));

    let pole = chunks
        .iter()
        .find(|c| c.kind == KIND_SKEL_MESH && &c.name == b"hf_w")
        .expect("hf_w mesh");
    let pole = skel_mesh::parse(DatId::from_name(&pole.name), pole.data);
    assert!(pole.meshes.iter().all(|m| m.cloth.is_none()));

    let idle = chunks
        .iter()
        .find(|c| c.kind == KIND_SKEL_ANIM && &c.name == b"idl0")
        .expect("idl0 motion");
    let idle = skel_anim::parse(DatId::from_name(&idle.name), idle.data);
    let markers = idle.joint_markers(u32::from(FLAG_BONE));
    assert_eq!(markers.translation, [false; 3]);
    assert_eq!(markers.scale, [false; 3]);
    let frames = &idle.key_frame_sets[&u32::from(FLAG_BONE)];
    assert!(frames.windows(2).all(|w| w[0].rotation == w[1].rotation));
}
