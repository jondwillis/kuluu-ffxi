//! The extra draws of an element mesh whose models name different textures.
//!
//! The generator rebuilds one mesh. This module moves the triangles of each later part to its
//! own mesh, drawn by a child of the generator's entity, so visibility, transform and despawn
//! follow the generator.

use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::Indices;
use bevy::prelude::*;

use super::{empty_mesh, LiveGenerator, ParticleSimulator};
use crate::ffxi_particle_material::FfxiParticleMaterial;

#[derive(Clone, Debug)]
pub(super) struct TemplatePart {
    pub(super) index_count: usize,
    pub(super) texture: Option<Handle<Image>>,
}

/// The generator entity already has the children that draw its later parts.
#[derive(Component)]
pub struct ParticleMeshPartsAttached;

/// Gives `g` one mesh for each part after the first.
pub(super) fn allocate(g: &mut LiveGenerator, meshes: &mut Assets<Mesh>) {
    let later = g.template.parts.len().saturating_sub(1);
    while g.part_meshes.len() < later {
        g.part_meshes.push(meshes.add(empty_mesh()));
    }
}

/// Splits the index list of a rebuilt mesh into one list per part. The list repeats the template's
/// runs once per element. A list of another length is the hidden primitive of a mesh with no
/// element, and every part takes it.
fn split_indices(indices: &[u32], counts: &[usize]) -> Vec<Vec<u32>> {
    let per_element: usize = counts.iter().sum();
    if per_element == 0 || !indices.len().is_multiple_of(per_element) {
        return vec![indices.to_vec(); counts.len()];
    }
    let mut split = vec![Vec::new(); counts.len()];
    for element in indices.chunks_exact(per_element) {
        let mut rest = element;
        for (run, &count) in split.iter_mut().zip(counts) {
            let (head, tail) = rest.split_at(count);
            run.extend_from_slice(head);
            rest = tail;
        }
    }
    split
}

/// Leaves part 0's triangles in `mesh` and returns the meshes of the later parts. `None` for a
/// mesh with fewer than two parts, which stays as it is.
pub(super) fn split(mesh: &mut Mesh, parts: &[TemplatePart]) -> Option<Vec<Mesh>> {
    if parts.len() < 2 {
        return None;
    }
    let Some(Indices::U32(indices)) = mesh.indices() else {
        return None;
    };
    let counts: Vec<usize> = parts.iter().map(|part| part.index_count).collect();
    let mut runs = split_indices(indices, &counts).into_iter();
    let first = runs.next()?;
    let later = runs
        .map(|run| {
            let mut part = mesh.clone();
            part.insert_indices(Indices::U32(run));
            part
        })
        .collect();
    mesh.insert_indices(Indices::U32(first));
    Some(later)
}

pub(super) fn store(g: &LiveGenerator, split: Vec<Mesh>, meshes: &mut Assets<Mesh>) {
    for (handle, part) in g.part_meshes.iter().zip(split) {
        if let Some(mut mesh) = meshes.get_mut(handle) {
            *mesh = part;
        }
    }
}

/// Spawns the child draws of each generator that has part meshes and no children yet.
pub fn attach_particle_mesh_parts(
    sim: Option<Res<ParticleSimulator>>,
    parents: Query<&MeshMaterial3d<FfxiParticleMaterial>, Without<ParticleMeshPartsAttached>>,
    materials: Option<ResMut<Assets<FfxiParticleMaterial>>>,
    mut commands: Commands,
) {
    let (Some(sim), Some(mut materials)) = (sim, materials) else {
        return;
    };
    for g in sim.generators.iter().filter(|g| !g.part_meshes.is_empty()) {
        let Ok(parent) = parents.get(g.entity) else {
            continue;
        };
        let Some(first) = materials.get(&parent.0).cloned() else {
            continue;
        };
        for (index, (mesh, part)) in g
            .part_meshes
            .iter()
            .zip(g.template.parts.iter().skip(1))
            .enumerate()
        {
            let material = first.for_mmb_part(&g.def, part.texture.clone(), index + 1);
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(materials.add(material)),
                Transform::IDENTITY,
                Visibility::Inherited,
                NoFrustumCulling,
                NotShadowCaster,
                NotShadowReceiver,
                ChildOf(g.entity),
            ));
        }
        commands.entity(g.entity).insert(ParticleMeshPartsAttached);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::PrimitiveTopology;

    fn mesh_with(indices: Vec<u32>) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0_f32; 3]; 12]);
        mesh.insert_indices(Indices::U32(indices));
        mesh
    }

    fn part(index_count: usize) -> TemplatePart {
        TemplatePart {
            index_count,
            texture: None,
        }
    }

    fn indices_of(mesh: &Mesh) -> Vec<u32> {
        match mesh.indices() {
            Some(Indices::U32(indices)) => indices.clone(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn each_part_takes_its_own_run_of_every_element() {
        let mut mesh = mesh_with((0..18).collect());
        let later = split(&mut mesh, &[part(3), part(6)]).expect("two parts");
        assert_eq!(indices_of(&mesh), [0, 1, 2, 9, 10, 11]);
        assert_eq!(later.len(), 1);
        assert_eq!(
            indices_of(&later[0]),
            [3, 4, 5, 6, 7, 8, 12, 13, 14, 15, 16, 17]
        );
    }

    #[test]
    fn the_hidden_primitive_goes_to_every_part() {
        assert_eq!(
            split_indices(&[0, 1, 2], &[3, 6]),
            [vec![0, 1, 2], vec![0, 1, 2]]
        );
    }

    #[test]
    fn a_mesh_with_one_part_is_left_as_it_is() {
        for parts in [Vec::new(), vec![part(6)]] {
            let mut mesh = mesh_with((0..6).collect());
            assert!(split(&mut mesh, &parts).is_none());
            assert_eq!(indices_of(&mesh), [0, 1, 2, 3, 4, 5]);
        }
    }
}
