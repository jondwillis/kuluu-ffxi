//! Triangles of a distortion-model mesh element (link kinds 0x0B and 0x1D with the distortion
//! render-state bit), such as the lenses of a Barfire cast. The element draws no surface of its
//! own; `kuluu_render_gfx::distortion_ring` draws its triangles over the view, textured with a
//! copy of the scene. docs/distortion-mesh-barfire-contract-implement-b978-w41-20261223.md.

use bevy::prelude::*;
use ffxi_dat::particle_gen::ParticleMeshKind;
use kuluu_render_core::element_sort::transparent_sort_bias;

use crate::ffxi_particle_material::halo_depth_shift;

use super::{rebuild_mesh_shifted, CameraView, CelestialClock, LiveGenerator, Particle};
use kuluu_render_gfx::distortion_ring::{DistortionRingDraws, RingElementKind, RingVertex};

/// A weighted-mesh template doubles its authored colour bytes, whatever file it came from. The
/// reference draws a spell's weighted mesh with the bytes as authored: a Barfire draw keeps the
/// copy at its own brightness. A static mesh of a spell file already has the authored scale.
const RAW_COLOR_SCALE: f32 =
    ffxi_dat::d3m::VERTEX_COLOR_DIVISOR / ffxi_dat::d3m::RAW_VERTEX_COLOR_DIVISOR;

/// Whether `g` draws its mesh through the screen-copy pass. Zone weather and camera-placed
/// generators stay undrawn: the reference draws nothing for the Heat Wave mesh.
pub(super) fn draws(g: &LiveGenerator) -> bool {
    matches!(
        g.def.mesh_kind,
        ParticleMeshKind::StaticMesh | ParticleMeshKind::WeightedMesh
    ) && !g.weather_container
        && !g.camera_relative
        && !g.camera_space
}

/// Appends the element's mesh triangles in world space as one element of `out`.
///
/// The reference draws the mesh with the world matrix `T(d, d, 0) * element`, where `d` is the
/// generator's op 0x32 offset, and samples the scene copy at the screen position each vertex has
/// without that move (docs/distortion-mesh-barfire-contract-implement-b978-w41-20261223.md).
pub(super) fn collect(
    g: &LiveGenerator,
    view: CameraView,
    clock: &CelestialClock,
    out: &mut DistortionRingDraws,
) {
    if g.template.indices.is_empty() || g.particles.is_empty() {
        return;
    }
    let build = |shift: &dyn Fn(&Particle) -> Vec2| {
        let mut mesh = Mesh::new(
            bevy::mesh::PrimitiveTopology::TriangleList,
            bevy::asset::RenderAssetUsages::MAIN_WORLD,
        );
        rebuild_mesh_shifted(g, view, clock, shift, &mut mesh);
        mesh
    };
    let authored = g.def.haze_offset.unwrap_or(0.0);
    let (still, drawn) = (
        build(&|_| Vec2::ZERO),
        build(&|p| Vec2::splat(g.tracks.haze_offset.at(p, authored))),
    );
    let (
        Some(bevy::mesh::VertexAttributeValues::Float32x3(sample)),
        Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)),
        Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)),
        Some(bevy::mesh::VertexAttributeValues::Float32x4(factors)),
        Some(bevy::mesh::Indices::U32(indices)),
    ) = (
        still.attribute(Mesh::ATTRIBUTE_POSITION),
        drawn.attribute(Mesh::ATTRIBUTE_POSITION),
        drawn.attribute(Mesh::ATTRIBUTE_COLOR),
        drawn.attribute(Mesh::ATTRIBUTE_TANGENT),
        drawn.indices(),
    )
    else {
        return;
    };
    let color_scale = match g.def.mesh_kind {
        ParticleMeshKind::WeightedMesh => RAW_COLOR_SCALE,
        _ => 1.0,
    };
    let vertex = |i: u32| {
        let i = i as usize;
        let world = |p: [f32; 3]| g.entity_world.transform_point(Vec3::from_array(p));
        RingVertex {
            world: world(positions[i]),
            sample: world(sample[i]),
            diffuse: (Vec4::from_array(colors[i]) * color_scale)
                .min(Vec4::ONE)
                .to_array(),
            factor: factors[i],
        }
    };
    let mut triangles = Vec::new();
    for tri in indices.as_chunks::<3>().0 {
        let verts = [vertex(tri[0]), vertex(tri[1]), vertex(tri[2])];
        if verts
            .iter()
            .all(|v| v.diffuse[3] == 0.0 || v.factor[3] == 0.0)
        {
            continue;
        }
        triangles.extend(verts);
    }
    out.push_element(
        RingElementKind::Mesh,
        transparent_sort_bias(&g.def, 0),
        halo_depth_shift(&g.def),
        triangles,
    );
}
