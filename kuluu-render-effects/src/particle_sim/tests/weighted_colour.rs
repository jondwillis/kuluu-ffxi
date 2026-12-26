use super::super::weighted;
use bevy::math::Vec4;
use ffxi_dat::weighted_mesh::{Pose, WeightedMesh};

#[test]
fn weighted_mesh_colour_bytes_are_doubled_before_the_shader_clamp() {
    let mesh = WeightedMesh {
        texture: (String::new(), String::new()),
        poses: vec![Pose {
            positions: vec![[0.0; 3]],
            normals: vec![[0.0, 1.0, 0.0]],
        }],
        corners: vec![(0, 0); 3],
        uvs: vec![[0.0; 2]; 3],
        colors: vec![[200, 200, 200, 128], [64, 64, 64, 64], [0; 4]],
    };
    let drawn: Vec<Vec4> = weighted::templates(&mesh)[0]
        .colors
        .iter()
        .map(|colour| colour.min(Vec4::ONE))
        .collect();
    assert_eq!(drawn, [Vec4::ONE, Vec4::splat(0.5), Vec4::ZERO]);
}
