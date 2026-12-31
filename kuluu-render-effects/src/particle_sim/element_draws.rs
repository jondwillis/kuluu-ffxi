//! The sort points of depth-sorted elements, and the separate draws of one generator.
//!
//! The reference sorts each element by the view depth of its own origin plus its offset, whatever
//! the extent of its mesh. Two generators at one place can therefore draw in turns: in the light
//! beam of Stellar Fulcrum the source-alpha sheets `hks1` draw between the additive sheets `hks2`.
//! Bevy sorts one mesh by the centre of its box, which for a column hundreds of yalms high lies far
//! from the origin. A generator that takes turns with another one draws each run of its elements
//! ([`draw_runs`](super::draw_runs)) by itself: the first with its own entity, and the others with
//! children of it. Every other depth-sorted generator keeps one draw, which sorts at the centre of
//! its element origins and holds the elements in the reference order.
//! Reference observations: `docs/particle-depth-key-origin-static-read-implement-2d89-w80-20261228.json`
//! and `docs/particle-sprite-draw-turns-implement-2d89-w128-20261228.json`.

use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, VertexAttributeValues};
use bevy::prelude::*;
use std::ops::Range;

use super::draw_runs::{only_adds, orders_elements, separable, table_order};
use super::{
    draw_distance_alpha, is_lamp_halo_def, particle_draw, CameraView, CelestialClock, DrawPriority,
    LiveGenerator, ParticleSimulator,
};
use crate::ffxi_particle_material::FfxiParticleMaterial;

/// Where one draw sorts: a point, and what to add to its sort distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SortPoint {
    pub(crate) at: Vec3,
    pub(crate) tie: f32,
}

#[derive(Clone, Default)]
pub(super) struct ElementDraws {
    /// The elements of each draw in this frame, farthest first. Empty for one draw of them all.
    pub(super) runs: Vec<Vec<usize>>,
    /// The world sort point of each of `runs`, or of the one draw of a generator that others take
    /// turns with. Empty for a generator that takes no turns.
    pub(super) turns: Vec<SortPoint>,
    /// The elements were large enough on the screen to take turns in the last frame.
    pub(super) large: bool,
    /// The `runs` that the meshes hold.
    built: Vec<Vec<usize>>,
    /// The centre of the element origins, in the frame of the generator's entity.
    centre: Option<Vec3>,
    /// The meshes of the draws after the first.
    later: Vec<Handle<Mesh>>,
    /// The children that draw `later`.
    entities: Vec<Entity>,
}

/// Whether the elements of `g` sort by their view depth.
pub(super) fn depth_sorted(g: &LiveGenerator) -> bool {
    g.def.draw_priority != DrawPriority::Pinned && !g.camera_space && !is_lamp_halo_def(&g.def)
}

/// The origin, in the entity's frame, and the birth number of each element that `rebuild_mesh`
/// writes, oldest first.
pub(super) fn drawn_origins(
    g: &LiveGenerator,
    cam_pos: Vec3,
    clock: &CelestialClock,
) -> Vec<(Vec3, u64)> {
    g.drawn_elements()
        .iter()
        .filter_map(|p| {
            let draw = particle_draw(g, p, clock);
            let world = g.entity_world.transform_point(draw.world);
            (draw_distance_alpha(g, &draw, world, cam_pos) != 0.0)
                .then_some((draw.world, p.birth_order))
        })
        .collect()
}

/// The centre of the box that holds `origins`.
pub(super) fn centre_of(origins: impl Iterator<Item = Vec3>) -> Option<Vec3> {
    origins
        .map(|at| (at, at))
        .reduce(|(lo, hi), (at, _)| (lo.min(at), hi.max(at)))
        .map(|(lo, hi)| (lo + hi) * 0.5)
}

fn slice_values(
    values: &VertexAttributeValues,
    range: Range<usize>,
) -> Option<VertexAttributeValues> {
    Some(match values {
        VertexAttributeValues::Float32x2(v) => {
            VertexAttributeValues::Float32x2(v.get(range)?.to_vec())
        }
        VertexAttributeValues::Float32x3(v) => {
            VertexAttributeValues::Float32x3(v.get(range)?.to_vec())
        }
        VertexAttributeValues::Float32x4(v) => {
            VertexAttributeValues::Float32x4(v.get(range)?.to_vec())
        }
        _ => return None,
    })
}

/// The indices and the vertex count of one of `count` equal elements of `mesh`.
fn element_size(mesh: &Mesh, count: usize) -> Option<(&[u32], usize)> {
    let Some(Indices::U32(indices)) = mesh.indices() else {
        return None;
    };
    let vertices = mesh.count_vertices();
    let equal = count > 0
        && !indices.is_empty()
        && indices.len().is_multiple_of(count)
        && vertices.is_multiple_of(count);
    equal.then(|| (indices.as_slice(), vertices / count))
}

/// The elements `run` of the `count` equal elements in `mesh`, in that order.
fn gather(mesh: &Mesh, count: usize, run: &[usize]) -> Option<Mesh> {
    let (indices, vertex_run) = element_size(mesh, count)?;
    let index_run = indices.len() / count;
    let mut part = Mesh::new(mesh.primitive_topology(), mesh.asset_usage);
    for (attribute, values) in mesh.attributes() {
        let mut elements = run.iter().map(|&element| {
            let first = element * vertex_run;
            slice_values(values, first..first + vertex_run)
        });
        let mut joined = elements.next()??;
        for element in elements {
            append(&mut joined, element?)?;
        }
        part.insert_attribute(*attribute, joined);
    }
    let mut run_indices = Vec::with_capacity(run.len() * index_run);
    for (place, &element) in run.iter().enumerate() {
        let from = (element * vertex_run) as u32;
        let to = (place * vertex_run) as u32;
        for index in &indices[element * index_run..(element + 1) * index_run] {
            run_indices.push(index.checked_sub(from)? + to);
        }
    }
    part.insert_indices(Indices::U32(run_indices));
    Some(part)
}

fn append(values: &mut VertexAttributeValues, more: VertexAttributeValues) -> Option<()> {
    match (values, more) {
        (VertexAttributeValues::Float32x2(v), VertexAttributeValues::Float32x2(m)) => v.extend(m),
        (VertexAttributeValues::Float32x3(v), VertexAttributeValues::Float32x3(m)) => v.extend(m),
        (VertexAttributeValues::Float32x4(v), VertexAttributeValues::Float32x4(m)) => v.extend(m),
        _ => return None,
    }
    Some(())
}

/// Puts the elements of a mesh with one draw in the reference order. That order holds until an
/// element moves or the camera turns, and both rebuild the mesh (`MeshKey`'s `order_view`).
fn order_whole(g: &LiveGenerator, origins: &[(Vec3, u64)], mesh: &mut Mesh) {
    let Some((eye, forward)) = g.view_depth_axis.filter(|_| !only_adds(&g.def)) else {
        return;
    };
    let keys: Vec<(f32, u64)> = origins
        .iter()
        .map(|&(at, birth)| {
            let world = g.entity_world.transform_point(at);
            ((world - eye).dot(forward), birth)
        })
        .collect();
    let mut order: Vec<usize> = (0..keys.len()).collect();
    order.sort_by(|&a, &b| table_order(keys[a], keys[b]));
    let Some((indices, _)) = element_size(mesh, keys.len()) else {
        return;
    };
    let index_run = indices.len() / keys.len();
    let ordered = order
        .iter()
        .flat_map(|&element| &indices[element * index_run..(element + 1) * index_run])
        .copied()
        .collect();
    mesh.insert_indices(Indices::U32(ordered));
}

/// Puts the elements of a mesh with several parts in the reference order, before the parts are
/// split. Each part keeps that order.
pub(super) fn order_parts(
    g: &LiveGenerator,
    cam: CameraView,
    clock: &CelestialClock,
    mesh: &mut Mesh,
) {
    if g.template.parts.len() > 1 && orders_elements(g) {
        order_whole(g, &drawn_origins(g, cam.pos, clock), mesh);
    }
}

/// Records where a rebuilt generator sorts and orders its elements. For a generator with several
/// runs, this leaves the first in `mesh` and returns the meshes of the others.
pub(super) fn split(
    g: &mut LiveGenerator,
    cam: CameraView,
    clock: &CelestialClock,
    mesh: &mut Mesh,
) -> Vec<Mesh> {
    g.element_draws.built = g.element_draws.runs.clone();
    g.element_draws.centre = None;
    if !depth_sorted(g) {
        return Vec::new();
    }
    let origins = drawn_origins(g, cam.pos, clock);
    g.element_draws.centre = centre_of(origins.iter().map(|&(at, _)| at));
    if !separable(g) {
        return Vec::new();
    }
    let runs = &g.element_draws.runs;
    if runs.is_empty() {
        order_whole(g, &origins, mesh);
        return Vec::new();
    }
    let parts: Option<Vec<Mesh>> = runs
        .iter()
        .map(|run| gather(mesh, origins.len(), run))
        .collect();
    let Some(mut parts) = parts else {
        // The whole mesh stays in the first draw.
        g.element_draws.built.truncate(1);
        g.element_draws.turns.truncate(1);
        return Vec::new();
    };
    *mesh = parts.remove(0);
    parts
}

/// Uploads the meshes of the later draws.
pub(super) fn store(g: &mut LiveGenerator, parts: Vec<Mesh>, meshes: &mut Assets<Mesh>) {
    for (index, part) in parts.into_iter().enumerate() {
        match g.element_draws.later.get(index) {
            Some(handle) => {
                if let Some(mut mesh) = meshes.get_mut(handle) {
                    *mesh = part;
                }
            }
            None => g.element_draws.later.push(meshes.add(part)),
        }
    }
}

impl ElementDraws {
    /// Whether the built meshes hold other runs than this frame needs.
    pub(super) fn needs_split(&self) -> bool {
        self.runs != self.built
    }

    /// The number of draws after the first.
    fn later_draws(&self) -> usize {
        self.built.len().saturating_sub(1)
    }

    /// Records the child that draws the next of the later meshes.
    pub(super) fn attach(&mut self, child: Entity) {
        self.entities.push(child);
    }
}

impl ParticleSimulator {
    /// The world sort point of each depth-sorted draw, by its entity.
    pub(crate) fn depth_sort_points(&self) -> impl Iterator<Item = (Entity, SortPoint)> + '_ {
        self.generators.iter().flat_map(|g| {
            let draws = &g.element_draws;
            let centre = draws.centre.filter(|_| draws.turns.is_empty());
            let points = draws
                .turns
                .iter()
                .copied()
                .chain(centre.map(|at| SortPoint {
                    at: g.entity_world.transform_point(at),
                    tie: 0.0,
                }));
            std::iter::once(g.entity)
                .chain(draws.entities.iter().copied())
                .zip(points)
        })
    }
}

/// Gives each later draw its child entity. A generator with fewer runs than before hides the
/// children that it does not use, and one that is back to one draw removes them all.
pub fn attach_particle_element_draws(
    sim: Option<ResMut<ParticleSimulator>>,
    parents: Query<&MeshMaterial3d<FfxiParticleMaterial>>,
    mut shown: Query<&mut Visibility>,
    mut commands: Commands,
) {
    let Some(mut sim) = sim else {
        return;
    };
    for g in &mut sim.generators {
        let draws = &mut g.element_draws;
        if draws.later.is_empty() {
            continue;
        }
        let live = draws.later_draws();
        if live == 0 {
            for child in draws.entities.drain(..) {
                commands.entity(child).try_despawn();
            }
            draws.later.clear();
            continue;
        }
        for (index, &child) in draws.entities.iter().enumerate() {
            if let Ok(mut visibility) = shown.get_mut(child) {
                visibility.set_if_neq(if index < live {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
        }
        let Ok(material) = parents.get(g.entity) else {
            continue;
        };
        for index in draws.entities.len()..draws.later.len() {
            let child = commands.spawn((
                Mesh3d(draws.later[index].clone()),
                material.clone(),
                Transform::IDENTITY,
                Visibility::Inherited,
                NoFrustumCulling,
                NotShadowCaster,
                NotShadowReceiver,
                ChildOf(g.entity),
            ));
            draws.attach(child.id());
        }
    }
}
