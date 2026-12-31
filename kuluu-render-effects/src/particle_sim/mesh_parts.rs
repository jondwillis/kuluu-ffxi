//! The extra draws of an element mesh that names more than one texture: the models of an MMB, or
//! the entries of a D3m (docs/charts/effects-mesh-entry-textures.md).
//!
//! The generator rebuilds one mesh. This module moves the triangles of each later part to its
//! own mesh, drawn by a child of the generator's entity, so visibility, transform and despawn
//! follow the generator.

use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, VertexAttributeValues};
use bevy::prelude::*;
use ffxi_dat::d3m::D3m;
use kuluu_render_gfx::action_assets::MmbMeshPart;

use super::{empty_mesh, D3mDrawPath, LiveGenerator, ParticleSimulator};
use crate::ffxi_particle_material::FfxiParticleMaterial;

#[derive(Clone, Debug)]
pub(super) struct TemplatePart {
    pub(super) index_count: usize,
    pub(super) texture: Option<Handle<Image>>,
    /// The stage table that the part draws through.
    pub(super) path: D3mDrawPath,
}

impl TemplatePart {
    pub(super) fn of_mmb(part: &MmbMeshPart, texture: Option<Handle<Image>>) -> Self {
        Self {
            index_count: part.index_count,
            path: if texture.is_some() {
                D3mDrawPath::Mmb
            } else {
                D3mDrawPath::MmbUntextured
            },
            texture,
        }
    }
}

/// One part for each entry of `d3m`, in draw order. `bind` gives the texture of the material at
/// an index; a miss leaves that entry alone on the textured table with a white texel. Empty for a
/// mesh with one entry, which needs no split.
pub(super) fn of_d3m(
    d3m: &D3m,
    mut bind: impl FnMut(usize) -> Option<Handle<Image>>,
) -> Vec<TemplatePart> {
    if d3m.entries.len() < 2 {
        return Vec::new();
    }
    d3m.entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.num_triangles > 0)
        .map(|(index, entry)| TemplatePart {
            index_count: entry.num_triangles * 3,
            texture: entry.texture_name.and_then(|_| bind(index)),
            path: if entry.texture_name.is_some() {
                D3mDrawPath::D3m
            } else {
                D3mDrawPath::D3mUntextured
            },
        })
        .collect()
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

fn pick<T: Copy>(values: &[T], kept: &[usize]) -> Option<Vec<T>> {
    kept.iter().map(|&at| values.get(at).copied()).collect()
}

/// The opposite corners of the box that holds every vertex of `mesh`.
fn box_corners(mesh: &Mesh) -> Option<[[f32; 3]; 2]> {
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return None;
    };
    points
        .iter()
        .map(|&point| (Vec3::from_array(point), Vec3::from_array(point)))
        .reduce(|(lo, hi), (at, _)| (lo.min(at), hi.max(at)))
        .map(|(lo, hi)| [lo.to_array(), hi.to_array()])
}

/// The triangles `indices` of `mesh` with only the vertices that they use.
///
/// The renderer sorts a draw that has no sort point of its own at the centre of its vertex box.
/// Two unused vertices at the `corners` of the whole mesh keep that centre equal for all parts, so
/// the sort bias of each part alone decides their order.
fn compact(mesh: &Mesh, indices: &[u32], corners: [[f32; 3]; 2]) -> Option<Mesh> {
    const UNUSED: u32 = u32::MAX;
    let mut place = vec![UNUSED; mesh.count_vertices()];
    let mut kept: Vec<usize> = Vec::with_capacity(indices.len() + corners.len());
    let mut renumbered = Vec::with_capacity(indices.len());
    for &index in indices {
        let slot = place.get_mut(index as usize)?;
        if *slot == UNUSED {
            *slot = kept.len() as u32;
            kept.push(index as usize);
        }
        renumbered.push(*slot);
    }
    let used = kept.len();
    kept.resize(used + corners.len(), 0);
    let mut part = Mesh::new(mesh.primitive_topology(), mesh.asset_usage);
    for (attribute, values) in mesh.attributes() {
        let picked = match values {
            VertexAttributeValues::Float32x2(v) => {
                VertexAttributeValues::Float32x2(pick(v, &kept)?)
            }
            VertexAttributeValues::Float32x3(v) => {
                let mut points = pick(v, &kept)?;
                if attribute.id == Mesh::ATTRIBUTE_POSITION.id {
                    points[used..].copy_from_slice(&corners);
                }
                VertexAttributeValues::Float32x3(points)
            }
            VertexAttributeValues::Float32x4(v) => {
                VertexAttributeValues::Float32x4(pick(v, &kept)?)
            }
            _ => return None,
        };
        part.insert_attribute(*attribute, picked);
    }
    part.insert_indices(Indices::U32(renumbered));
    Some(part)
}

/// Leaves part 0's triangles in `mesh` and returns the meshes of the later parts, each with its
/// own vertices only. `None` for a mesh with fewer than two parts, which stays as it is.
pub(super) fn split(mesh: &mut Mesh, parts: &[TemplatePart]) -> Option<Vec<Mesh>> {
    if parts.len() < 2 {
        return None;
    }
    let Some(Indices::U32(indices)) = mesh.indices() else {
        return None;
    };
    let counts: Vec<usize> = parts.iter().map(|part| part.index_count).collect();
    let corners = box_corners(mesh)?;
    let mut split: Vec<Mesh> = split_indices(indices, &counts)
        .iter()
        .map(|run| compact(mesh, run, corners))
        .collect::<Option<_>>()?;
    *mesh = split.remove(0);
    Some(split)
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
            let material = first.for_mesh_part(&g.def, part.texture.clone(), part.path, index + 1);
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

    /// A mesh whose vertex `n` stands at `x = n`.
    fn mesh_with(indices: Vec<u32>) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        let points: Vec<[f32; 3]> = (0..18).map(|n| [n as f32, 0.0, 0.0]).collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
        mesh.insert_indices(Indices::U32(indices));
        mesh
    }

    fn part(index_count: usize) -> TemplatePart {
        TemplatePart {
            index_count,
            texture: None,
            path: D3mDrawPath::D3m,
        }
    }

    fn points_of(mesh: &Mesh) -> &[[f32; 3]] {
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|values| values.as_float3())
            .expect("positions")
    }

    /// The vertex numbers of the source mesh that the triangles of `mesh` use.
    fn drawn_of(mesh: &Mesh) -> Vec<u32> {
        let Some(Indices::U32(indices)) = mesh.indices() else {
            return Vec::new();
        };
        indices
            .iter()
            .map(|&index| points_of(mesh)[index as usize][0] as u32)
            .collect()
    }

    #[test]
    fn each_part_takes_its_own_run_of_every_element() {
        let mut mesh = mesh_with((0..18).collect());
        let later = split(&mut mesh, &[part(3), part(6)]).expect("two parts");
        assert_eq!(drawn_of(&mesh), [0, 1, 2, 9, 10, 11]);
        assert_eq!(later.len(), 1);
        assert_eq!(
            drawn_of(&later[0]),
            [3, 4, 5, 6, 7, 8, 12, 13, 14, 15, 16, 17]
        );
    }

    #[test]
    fn a_part_holds_its_own_vertices_and_the_box_of_the_whole_mesh() {
        let mut mesh = mesh_with(vec![0, 1, 2, 2, 1, 3, 4, 5, 17]);
        let later = split(&mut mesh, &[part(6), part(3)]).expect("two parts");
        assert_eq!(drawn_of(&mesh), [0, 1, 2, 2, 1, 3]);
        assert_eq!(drawn_of(&later[0]), [4, 5, 17]);
        for (part, own) in [(&mesh, 4), (&later[0], 3)] {
            let points = points_of(part);
            assert_eq!(points.len(), own + 2);
            assert_eq!(points[own..], [[0.0; 3], [17.0, 0.0, 0.0]]);
        }
    }

    #[test]
    fn a_d3m_gives_a_part_for_each_entry_that_has_triangles() {
        use ffxi_dat::d3m::D3mEntry;
        let entry = |name: Option<u8>, num_triangles| D3mEntry {
            texture_name: name.map(|letter| [letter; 16]),
            num_triangles,
        };
        let mesh = |entries: Vec<D3mEntry>| D3m {
            name: *b"mesh",
            num_triangles: 0,
            material_count: 1,
            texture_name: [b'a'; 16],
            entries,
            vertices: Vec::new(),
        };
        // The second material resolves to nothing.
        let bind = |index: usize| (index != 1).then(Handle::<Image>::default);
        let several = mesh(vec![
            entry(Some(b'a'), 16),
            entry(Some(b'b'), 8),
            entry(Some(b'c'), 0),
            entry(None, 2),
        ]);
        let parts: Vec<_> = of_d3m(&several, bind)
            .iter()
            .map(|part| (part.index_count, part.texture.is_some(), part.path))
            .collect();
        assert_eq!(
            parts,
            [
                (48, true, D3mDrawPath::D3m),
                (24, false, D3mDrawPath::D3m),
                (6, false, D3mDrawPath::D3mUntextured),
            ]
        );
        assert!(of_d3m(&mesh(vec![entry(Some(b'a'), 16)]), bind).is_empty());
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
            assert_eq!(drawn_of(&mesh), [0, 1, 2, 3, 4, 5]);
        }
    }
}
