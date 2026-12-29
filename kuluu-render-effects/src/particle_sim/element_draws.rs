//! The sort points of depth-sorted elements, and the separate draws of a mesh generator's elements.
//!
//! The reference sorts each element by the view depth of its own origin plus its offset, whatever
//! the extent of its mesh. Two generators at one place can therefore draw in turns: in the light
//! beam of Stellar Fulcrum the source-alpha sheets `hks1` draw between the additive sheets `hks2`.
//! Bevy sorts one mesh by the centre of its box, which for a column hundreds of yalms high lies far
//! from the origin. A generator of a few mesh elements therefore draws each element by itself, as a
//! child of its own entity. Every other depth-sorted generator keeps one draw, which sorts at the
//! centre of its element origins.
//! Reference observation: `docs/particle-depth-key-origin-static-read-implement-2d89-w80-20261228.json`.

use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, VertexAttributeValues};
use bevy::prelude::*;
use std::ops::Range;

use super::{
    draw_distance_alpha, empty_mesh, is_batched_sheet, is_lamp_halo_def, particle_draw, CameraView,
    CelestialClock, DrawPriority, LiveGenerator, ParticleMeshKind, ParticleSimulator,
};
use crate::ffxi_particle_material::FfxiParticleMaterial;

/// The most elements that draw one by one. Each costs one draw call; a particle spray keeps one.
const MAX_SEPARATE_ELEMENTS: usize = 12;
/// Added to the sort distance for each newer element of the same generator. Among equal keys the
/// reference draws the newest element first
/// (`docs/particle-equal-key-draw-order-static-read-implement-d433-w171-20261226.json`).
const NEWER_ELEMENT_STEP: f32 = 1e-4;

/// Where one draw sorts: a point, and what to add to its sort distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SortPoint {
    pub(crate) at: Vec3,
    pub(crate) tie: f32,
}

#[derive(Clone, Default)]
pub(super) struct ElementDraws {
    /// One point for each draw, in the frame of the generator's entity. The first belongs to that
    /// entity itself.
    points: Vec<SortPoint>,
    /// The meshes of the draws after the first. A mesh past the live draws is empty.
    later: Vec<Handle<Mesh>>,
    /// The children that draw `later`.
    entities: Vec<Entity>,
}

/// Whether the elements of `g` sort by their view depth.
fn depth_sorted(g: &LiveGenerator) -> bool {
    g.def.draw_priority != DrawPriority::Pinned && !g.camera_space && !is_lamp_halo_def(&g.def)
}

/// Whether each element of `g` is one copy of a fixed mesh with a single texture.
fn draws_whole_meshes(g: &LiveGenerator) -> bool {
    g.def.mesh_kind == ParticleMeshKind::StaticMesh
        && g.template.parts.len() < 2
        && g.footprint.is_none()
        && !is_batched_sheet(&g.def)
}

/// The origins of the elements that `rebuild_mesh` writes, in the entity's frame, oldest first.
fn drawn_origins(g: &LiveGenerator, cam: CameraView, clock: &CelestialClock) -> Vec<Vec3> {
    g.drawn_elements()
        .iter()
        .filter_map(|p| {
            let draw = particle_draw(g, p, clock);
            let world = g.entity_world.transform_point(draw.world);
            (draw_distance_alpha(g, &draw, world, cam.pos) != 0.0).then_some(draw.world)
        })
        .collect()
}

fn element_points(origins: &[Vec3]) -> Vec<SortPoint> {
    origins
        .iter()
        .enumerate()
        .map(|(age_rank, &at)| SortPoint {
            at,
            tie: -(age_rank as f32) * NEWER_ELEMENT_STEP,
        })
        .collect()
}

fn centre_point(origins: &[Vec3]) -> Option<SortPoint> {
    let first = *origins.first()?;
    let (lo, hi) = origins
        .iter()
        .fold((first, first), |(lo, hi), &at| (lo.min(at), hi.max(at)));
    Some(SortPoint {
        at: (lo + hi) * 0.5,
        tie: 0.0,
    })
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

/// One mesh for each of `count` equal elements, or `None` when `mesh` does not hold that many.
fn split_elements(mesh: &Mesh, count: usize) -> Option<Vec<Mesh>> {
    let Some(Indices::U32(indices)) = mesh.indices() else {
        return None;
    };
    let vertices = mesh.count_vertices();
    if indices.is_empty() || !indices.len().is_multiple_of(count) || !vertices.is_multiple_of(count)
    {
        return None;
    }
    let (index_run, vertex_run) = (indices.len() / count, vertices / count);
    indices
        .chunks_exact(index_run)
        .enumerate()
        .map(|(element, run)| {
            let base = element * vertex_run;
            let mut part = Mesh::new(mesh.primitive_topology(), mesh.asset_usage);
            for (attribute, values) in mesh.attributes() {
                let values = slice_values(values, base..base + vertex_run)?;
                part.insert_attribute(*attribute, values);
            }
            let run: Option<Vec<u32>> = run
                .iter()
                .map(|index| index.checked_sub(base as u32))
                .collect();
            part.insert_indices(Indices::U32(run?));
            Some(part)
        })
        .collect()
}

/// Records where a rebuilt generator sorts. For a generator that draws its elements one by one,
/// this leaves the oldest element in `mesh` and returns the meshes of the newer ones.
pub(super) fn split(
    g: &mut LiveGenerator,
    cam: CameraView,
    clock: &CelestialClock,
    mesh: &mut Mesh,
) -> Vec<Mesh> {
    g.element_draws.points.clear();
    if !depth_sorted(g) {
        return Vec::new();
    }
    let origins = drawn_origins(g, cam, clock);
    if (2..=MAX_SEPARATE_ELEMENTS).contains(&origins.len()) && draws_whole_meshes(g) {
        if let Some(mut elements) = split_elements(mesh, origins.len()) {
            g.element_draws.points = element_points(&origins);
            *mesh = elements.remove(0);
            return elements;
        }
    }
    g.element_draws.points.extend(centre_point(&origins));
    Vec::new()
}

/// Uploads the meshes of the later draws, and empties the ones that no element uses now.
pub(super) fn store(
    g: &mut LiveGenerator,
    elements: Vec<Mesh>,
    was_later: usize,
    meshes: &mut Assets<Mesh>,
) {
    let live = elements.len();
    for (index, element) in elements.into_iter().enumerate() {
        match g.element_draws.later.get(index) {
            Some(handle) => {
                if let Some(mut mesh) = meshes.get_mut(handle) {
                    *mesh = element;
                }
            }
            None => g.element_draws.later.push(meshes.add(element)),
        }
    }
    let unused = live..was_later.max(live);
    for handle in g.element_draws.later.get(unused).into_iter().flatten() {
        if let Some(mut mesh) = meshes.get_mut(handle) {
            *mesh = empty_mesh();
        }
    }
}

impl ElementDraws {
    /// The number of draws after the first.
    pub(super) fn later_draws(&self) -> usize {
        self.points.len().saturating_sub(1)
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
            std::iter::once(g.entity)
                .chain(g.element_draws.entities.iter().copied())
                .zip(g.element_draws.points.iter().map(|point| SortPoint {
                    at: g.entity_world.transform_point(point.at),
                    ..*point
                }))
        })
    }
}

/// Spawns the child draws of the element meshes that have none yet.
pub fn attach_particle_element_draws(
    sim: Option<ResMut<ParticleSimulator>>,
    parents: Query<&MeshMaterial3d<FfxiParticleMaterial>>,
    mut commands: Commands,
) {
    let Some(mut sim) = sim else {
        return;
    };
    for g in &mut sim.generators {
        let draws = &mut g.element_draws;
        if draws.entities.len() == draws.later.len() {
            continue;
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
