import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::forward_io::VertexOutput;
import kuluu_render_gfx::sky_backdrop::{SkyBackdrop, decode, sky_backdrop};

// Screen-space sky gradient.
//
// 8 colors paired with 8 altitudes (polar-angle fractions, horizon to
// zenith). For each fragment, sky_backdrop.wesl finds the two rings
// bracketing the ray and blends their colors.
//
// The mesh is an inverted UVSphere centered on the camera; that
// turns interior fragments into "sky pixels" whose world-space ray
// direction is what we sample.
//
// Uniform layout: WGSL forbids `var<uniform>` of bare array types —
// the uniform global must be a struct. `SkyboxUniform` mirrors the
// Rust-side `SkyboxUniform` exactly so `AsBindGroup`'s std140 layout
// is byte-compatible with this declaration.
//
// Bind-group index: Bevy 0.17 puts the mesh storage buffer at group 2
// (`bevy_pbr::mesh_bindings::mesh: array<Mesh>`) and material bind
// groups at `MATERIAL_BIND_GROUP_INDEX = 3` — see
// `bevy_pbr/src/material.rs:66`. Using `@group(2)` here collides with
// the mesh-bindings slot and produces a cryptic
// `Storage class Storage doesn't match Uniform` pipeline-layout
// mismatch. The `constants::MATERIAL_BIND_GROUP` placeholder is substituted
// by Bevy's shader processor (`material.rs:473`) to the right group
// even if Bevy reshuffles indices in a future version.

struct SkyboxUniform {
    colors: array<vec4<f32>, 8>,
    altitudes_packed: array<vec4<f32>, 2>,
    // x = coverage [0,1], y = opacity [0,1] (0 disables the layer),
    // zw = UV scroll offset. Procedural clouds, Enhanced style only.
    cloud_params: vec4<f32>,
    extra: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> data: SkyboxUniform;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // World-space ray direction from camera to this fragment. The
    // skybox sphere is centered on the camera, so the unnormalized
    // direction is just (world_pos - cam_pos).
    let cam_pos = view.world_position;
    let ray = normalize(in.world_position.xyz - cam_pos);
    // The rings are gamma-encoded (skybox.rs dome_ring_colors). The reference Gouraud-shades
    // them into a non-sRGB target, so the blend runs on stored bytes and only the result is
    // decoded for the linear frame. sky_backdrop.wesl owns the ring lookup, which the additive
    // sky layers share.
    let col = decode(sky_backdrop(SkyBackdrop(data.colors, data.altitudes_packed), ray));

    // Clouds are mesh-rendered from the weat/<type>/ DAT (zone_clouds.rs); the
    // dome is pure gradient. cloud_params is retained in the uniform for layout
    // compatibility but no longer drives a procedural layer here.
    return vec4<f32>(col, 1.0);
}
