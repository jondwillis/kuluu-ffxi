use super::*;
use ffxi_dat::particle_gen::WEIGHTED_MESH_WEIGHTS;
use ffxi_dat::weighted_mesh::WeightedMesh;

pub(super) fn templates(mesh: &WeightedMesh) -> Vec<SpriteTemplate> {
    mesh.poses
        .iter()
        .map(|pose| SpriteTemplate {
            positions: mesh
                .corners
                .iter()
                .map(|&(index, _)| Vec3::from_array(pose.positions[index]))
                .collect(),
            normals: mesh
                .corners
                .iter()
                .map(|&(_, index)| Vec3::from_array(pose.normals[index]))
                .collect(),
            indices: (0..mesh.corners.len() as u32).collect(),
            uvs: mesh.uvs.clone(),
            colors: mesh
                .colors
                .iter()
                .map(|&rgba| Vec4::from_array(rgba.map(|v| f32::from(v) / 128.0)))
                .collect(),
            parts: Vec::new(),
        })
        .collect()
}

pub(super) fn weights(
    g: &LiveGenerator,
    progress: f32,
    day_fraction: f32,
    distance: f32,
) -> Option<[f32; WEIGHTED_MESH_WEIGHTS]> {
    if g.def.mesh_kind != ParticleMeshKind::WeightedMesh || g.sprite_frames.is_empty() {
        return None;
    }
    let mut weights = [0.0; WEIGHTED_MESH_WEIGHTS];
    for (i, weight) in weights.iter_mut().enumerate().take(g.sprite_frames.len()) {
        if let Some(track) = &g.tracks.weights[i] {
            let flags = g.def.weight_flags[i];
            let repeats = (flags >> 5) & 0x1ff;
            let t = if flags & 0x10 != 0 {
                day_fraction
            } else if repeats != 0 {
                (progress * repeats as f32).fract()
            } else {
                progress
            };
            *weight = track.sample(t);
        }
    }
    // sec3 0x6E overrides the first two pose weights with the band over the draw distance.
    if let Some(band) = g.def.weight_distance_band {
        let t = band.alpha(distance);
        weights[0] = t;
        weights[1] = 1.0 - t;
    }
    let sum: f32 = weights.iter().sum();
    if sum > f32::MIN_POSITIVE {
        weights.iter_mut().for_each(|w| *w /= sum);
    } else {
        weights[0] = 1.0;
    }
    Some(weights)
}

pub(super) fn vertex(
    frames: &[SpriteTemplate],
    weights: &[f32; WEIGHTED_MESH_WEIGHTS],
    i: usize,
) -> (Vec3, Vec3) {
    frames.iter().zip(weights).fold(
        (Vec3::ZERO, Vec3::ZERO),
        |(position, normal), (pose, weight)| {
            (
                position + pose.positions[i] * *weight,
                normal + pose.normals[i] * *weight,
            )
        },
    )
}
