//! Geometry and vertex colour of a distortion-model ring element (link kind 0x24 with the
//! distortion render-state bit). The element draws no surface of its own;
//! `kuluu_render_gfx::distortion_ring` draws its triangles as a screen-space pass.
//!
//! The contract is in docs/distortion-ring-ge34-contract-implement-6f5f-w49-20261214.json.

use bevy::prelude::*;
use ffxi_dat::particle_gen::RingSetup;

use super::{rebuild_mesh, CameraView, CelestialClock, LiveGenerator, SpriteTemplate};
use kuluu_render_core::element_sort::transparent_sort_bias;
use kuluu_render_gfx::distortion_ring::{DistortionRingDraws, RingElementKind, RingVertex};

/// Builds the ring as a triangle list in the element's own frame.
///
/// Strip `r` joins `radii[r]` and `radii[r + 1]`. Around it, vertex `k` sits at angle
/// `k * 2 pi / segments` from the +y axis toward +x, at `(sin a * radius, cos a * radius, 0)`.
/// Each vertex carries its radius's colour as byte/255. A ring with fewer than one segment or
/// fewer than two radii has no triangles.
pub(super) fn ring_template(setup: &RingSetup) -> SpriteTemplate {
    let segments = setup.segments.max(0) as u32;
    let strips = setup.radius_count.saturating_sub(1) as usize;
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    if segments == 0 {
        return SpriteTemplate {
            positions,
            uvs: Vec::new(),
            indices,
            colors,
            normals: Vec::new(),
            parts: Vec::new(),
        };
    }
    let step = std::f32::consts::TAU / segments as f32;
    for r in 0..strips {
        let base = positions.len() as u32;
        let inner_color = byte_color(setup.colors[r]);
        let outer_color = byte_color(setup.colors[r + 1]);
        for k in 0..segments {
            let (sin, cos) = (k as f32 * step).sin_cos();
            positions.push(Vec3::new(sin, cos, 0.0) * setup.radii[r]);
            colors.push(inner_color);
            positions.push(Vec3::new(sin, cos, 0.0) * setup.radii[r + 1]);
            colors.push(outer_color);
        }
        // One quad between spoke k and spoke k + 1, the last spoke closing on the first.
        for k in 0..segments {
            let next = (k + 1) % segments;
            let (i0, o0) = (base + 2 * k, base + 2 * k + 1);
            let (i1, o1) = (base + 2 * next, base + 2 * next + 1);
            indices.extend([i0, o0, i1, i1, o0, o1]);
        }
    }
    let uvs = vec![[0.0; 2]; positions.len()];
    SpriteTemplate {
        positions,
        uvs,
        indices,
        colors,
        normals: Vec::new(),
        parts: Vec::new(),
    }
}

fn byte_color(c: [u8; 4]) -> Vec4 {
    Vec4::from_array(c.map(|b| b as f32 / u8::MAX as f32))
}

fn to_byte(v: f32) -> u32 {
    (v.clamp(0.0, 1.0) * u8::MAX as f32).round() as u32
}

/// The reference vertex colour: each ring-colour byte times the element-colour byte, shifted
/// right by 7 and kept to 8 bits. Above 0xFF the byte wraps. Inputs and output are byte/255.
pub(super) fn reference_diffuse(ring: Vec4, element: Vec4) -> [f32; 4] {
    let mut out = [0.0; 4];
    for (i, o) in out.iter_mut().enumerate() {
        let byte = ((to_byte(ring[i]) * to_byte(element[i])) >> 7) & 0xFF;
        *o = byte as f32 / u8::MAX as f32;
    }
    out
}

/// Appends the element's ring triangles in world space with the reference vertex colour, as one
/// element of `out`.
///
/// The mesh is placed and scaled exactly as `rebuild_mesh` places a drawn element. The pass
/// adds colour times alpha, so a triangle whose three vertices all have zero alpha, or all have
/// zero colour, adds nothing and is dropped.
pub(super) fn collect(
    g: &LiveGenerator,
    view: CameraView,
    clock: &CelestialClock,
    out: &mut DistortionRingDraws,
) {
    if g.template.indices.is_empty() || g.particles.is_empty() {
        return;
    }
    let mut mesh = Mesh::new(
        bevy::mesh::PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::MAIN_WORLD,
    );
    rebuild_mesh(g, view, clock, &mut mesh);
    let (
        Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)),
        Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)),
        Some(bevy::mesh::VertexAttributeValues::Float32x4(factors)),
        Some(bevy::mesh::Indices::U32(indices)),
    ) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.attribute(Mesh::ATTRIBUTE_COLOR),
        mesh.attribute(Mesh::ATTRIBUTE_TANGENT),
        mesh.indices(),
    )
    else {
        return;
    };
    let vertex = |i: u32| {
        let i = i as usize;
        let world = g
            .entity_world
            .transform_point(Vec3::from_array(positions[i]));
        RingVertex {
            world,
            sample: world,
            diffuse: reference_diffuse(Vec4::from_array(colors[i]), Vec4::from_array(factors[i])),
            factor: [0.0; 4],
        }
    };
    let mut triangles = Vec::new();
    for tri in indices.as_chunks::<3>().0 {
        let verts = [vertex(tri[0]), vertex(tri[1]), vertex(tri[2])];
        let clear = verts.iter().all(|v| v.diffuse[3] == 0.0)
            || verts.iter().all(|v| v.diffuse[..3] == [0.0; 3]);
        if clear {
            continue;
        }
        triangles.extend(verts);
    }
    out.push_element(
        RingElementKind::Ring,
        transparent_sort_bias(&g.def, 0),
        // The measured ring, ge34, has no offset. A ring with one was not measured, so it keeps
        // its true depth.
        0.0,
        triangles,
    );
}
